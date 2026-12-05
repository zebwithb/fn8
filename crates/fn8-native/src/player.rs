//! The clip player: a decoder thread, a play clock, frame selection with a count of dropped
//! frames, the waveform, and audio output that runs only when `FN8_ALLOW_AUDIO_RENDER=1`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use crate::media::{self, ClipInfo, DecodeStats, DecoderCommand, MediaError, Rgba, VideoFrame};

/// Peaks in the waveform of the player.
pub const WAVEFORM_BUCKETS: usize = 2048;

/// True when the owner allowed audio output for this run.
pub fn audio_render_allowed() -> bool {
    std::env::var("FN8_ALLOW_AUDIO_RENDER").is_ok_and(|v| v == "1")
}

/// Frame counts of a playback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayStats {
    /// Frames that were on screen in at least one drawn frame.
    pub shown: u64,
    /// Decoded frames that were replaced before any drawn frame showed them.
    pub dropped: u64,
    /// Draws where the frame due was not decoded yet.
    pub late: u64,
}

/// The waveform of the clip's first audio track.
pub struct Waveform {
    /// Per bucket: lowest and highest sample.
    pub peaks: Arc<[(f32, f32)]>,
}

/// Audio output state shared with the WASAPI thread.
struct AudioShared {
    /// Next sample frame to play.
    cursor: AtomicU64,
    playing: AtomicBool,
    stop: AtomicBool,
}

/// One open clip.
pub struct Player {
    /// The clip file.
    pub path: PathBuf,
    /// Length, frame rate and size.
    pub info: ClipInfo,
    /// Decoder counters.
    pub decode: Arc<DecodeStats>,
    /// Frame counts.
    pub stats: PlayStats,
    /// The waveform, when the audio thread has finished.
    pub waveform: Arc<Mutex<Option<Waveform>>>,
    /// True when audio output runs (`FN8_ALLOW_AUDIO_RENDER=1`).
    pub audio_out: bool,
    commands: Sender<DecoderCommand>,
    ready: Receiver<VideoFrame>,
    recycle: Sender<Rgba>,
    current: Option<(VideoFrame, bool)>,
    pending: Option<VideoFrame>,
    generation: u64,
    playing: bool,
    origin: Instant,
    offset: f64,
    audio: Option<Arc<AudioShared>>,
    threads: Vec<JoinHandle<()>>,
    ticking: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
    ticker: std::thread::Thread,
}

impl Player {
    /// Opens `path` and starts decoding frames that fit `max_w` × `max_h` pixels. `wake` runs
    /// when a frame or the waveform is ready.
    pub fn open(
        path: &Path,
        max_w: u32,
        max_h: u32,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Player, MediaError> {
        let info = media::probe(path)?;
        let out = media::fit(info.width, info.height, max_w, max_h);
        let ticking = Arc::new(AtomicBool::new(false));
        let closed = Arc::new(AtomicBool::new(false));
        let (commands, command_rx) = mpsc::channel();
        let (ready_tx, ready) = mpsc::sync_channel(3);
        let (recycle, recycled) = mpsc::channel();
        let decode = Arc::new(DecodeStats::default());
        let mut threads = Vec::new();
        {
            let path = path.to_path_buf();
            let decode = Arc::clone(&decode);
            let wake = Arc::clone(&wake);
            let ticking = Arc::clone(&ticking);
            let (tx, rx) = mpsc::sync_channel::<VideoFrame>(0);
            // A relay wakes the window for a frame that arrives while the clock stands; while
            // the clock runs, the ticker wakes it once per frame time.
            threads.push(std::thread::spawn(move || {
                if let Err(e) = media::run_decoder(&path, out, command_rx, tx, recycled, decode) {
                    eprintln!("fn8-native: video decoder stopped: {e}");
                }
            }));
            threads.push(std::thread::spawn(move || {
                for frame in rx {
                    if ready_tx.send(frame).is_err() {
                        return;
                    }
                    if !ticking.load(Ordering::Relaxed) {
                        wake();
                    }
                }
            }));
        }
        let ticker = {
            let wake = Arc::clone(&wake);
            let ticking = Arc::clone(&ticking);
            let closed = Arc::clone(&closed);
            let period = std::time::Duration::from_secs_f64(1.0 / info.fps.max(1.0));
            let handle = std::thread::spawn(move || {
                let mut next = Instant::now();
                while !closed.load(Ordering::Relaxed) {
                    if ticking.load(Ordering::Relaxed) {
                        // Deadlines, not plain sleeps, so the ticks do not drift behind.
                        next += period;
                        let now = Instant::now();
                        match next.checked_duration_since(now) {
                            Some(wait) => std::thread::sleep(wait),
                            None => next = now,
                        }
                        wake();
                    } else {
                        std::thread::park();
                        next = Instant::now();
                    }
                }
            });
            let thread = handle.thread().clone();
            threads.push(handle);
            thread
        };
        let audio_out = audio_render_allowed();
        let waveform = Arc::new(Mutex::new(None));
        let audio = audio_out.then(|| {
            Arc::new(AudioShared {
                cursor: AtomicU64::new(0),
                playing: AtomicBool::new(false),
                stop: AtomicBool::new(false),
            })
        });
        {
            let path = path.to_path_buf();
            let duration = info.duration;
            let waveform = Arc::clone(&waveform);
            let shared = audio.clone();
            let wake = Arc::clone(&wake);
            threads.push(std::thread::spawn(move || {
                match media::decode_audio(&path, duration, WAVEFORM_BUCKETS, shared.is_some()) {
                    Ok(clip) => {
                        *waveform.lock().unwrap_or_else(|p| p.into_inner()) = Some(Waveform {
                            peaks: clip.peaks.into(),
                        });
                        wake();
                        if let (Some(shared), Some(pcm)) = (shared, clip.pcm)
                            && let Err(e) =
                                audio_out::run(&shared, &pcm, clip.sample_rate, clip.channels)
                        {
                            eprintln!("fn8-native: audio output stopped: {e}");
                        }
                    }
                    Err(e) => eprintln!("fn8-native: no waveform: {e}"),
                }
            }));
        }
        Ok(Player {
            path: path.to_path_buf(),
            info,
            decode,
            stats: PlayStats::default(),
            waveform,
            audio_out,
            commands,
            ready,
            recycle,
            current: None,
            pending: None,
            generation: 0,
            playing: false,
            origin: Instant::now(),
            offset: 0.0,
            audio,
            threads,
            ticking,
            closed,
            ticker,
        })
    }

    /// The play position in seconds.
    pub fn position(&self) -> f64 {
        let p = if self.playing {
            self.offset + self.origin.elapsed().as_secs_f64()
        } else {
            self.offset
        };
        p.min(self.info.duration)
    }

    /// True while the clip plays.
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Starts or pauses playback. At the end, play starts again from 0.
    pub fn toggle(&mut self) {
        if self.playing {
            self.offset = self.position();
            self.set_playing(false);
        } else {
            if self.position() >= self.info.duration - 0.5 / self.info.fps {
                self.seek(0.0);
            }
            self.origin = Instant::now();
            self.set_playing(true);
        }
    }

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.ticking.store(playing, Ordering::Relaxed);
        self.ticker.unpark();
        self.sync_audio();
    }

    /// Moves to `seconds`.
    pub fn seek(&mut self, seconds: f64) {
        let seconds = seconds.clamp(0.0, self.info.duration);
        self.generation += 1;
        let _ = self.commands.send(DecoderCommand::Seek {
            seconds,
            generation: self.generation,
        });
        if let Some(frame) = self.pending.take() {
            let _ = self.recycle.send(frame.image);
        }
        while let Ok(frame) = self.ready.try_recv() {
            let _ = self.recycle.send(frame.image);
        }
        self.offset = seconds;
        self.origin = Instant::now();
        self.sync_audio();
    }

    fn sync_audio(&self) {
        if let Some(audio) = &self.audio {
            let rate = audio_out::RATE_HINT.load(Ordering::Relaxed) as f64;
            audio
                .cursor
                .store((self.position() * rate) as u64, Ordering::Relaxed);
            audio.playing.store(self.playing, Ordering::Relaxed);
        }
    }

    /// Takes the frames that are due. Returns true if the shown frame changed. Call it once
    /// per drawn frame, then [`Player::frame`].
    pub fn advance(&mut self) -> bool {
        let now = self.position();
        if self.playing && now >= self.info.duration {
            self.offset = self.info.duration;
            self.set_playing(false);
        }
        let half = 0.5 / self.info.fps;
        let mut changed = false;
        loop {
            let next = match self.pending.take() {
                Some(f) => f,
                None => match self.ready.try_recv() {
                    Ok(f) => f,
                    Err(_) => break,
                },
            };
            if next.generation != self.generation {
                let _ = self.recycle.send(next.image);
                continue;
            }
            // After a seek, the first frame shows even if the clock is before it.
            let first_after_seek = self
                .current
                .as_ref()
                .is_none_or(|(f, _)| f.generation != self.generation);
            if next.time <= now + half || first_after_seek {
                if let Some((old, shown)) = self.current.replace((next, false)) {
                    if !shown && old.generation == self.generation {
                        self.stats.dropped += 1;
                    }
                    let _ = self.recycle.send(old.image);
                }
                changed = true;
            } else {
                self.pending = Some(next);
                break;
            }
        }
        if self.playing && !changed && self.pending.is_none() {
            let due = self
                .current
                .as_ref()
                .is_some_and(|(f, _)| f.time + 1.5 / self.info.fps < now);
            if due && now < self.info.duration - 1.0 / self.info.fps {
                self.stats.late += 1;
            }
        }
        changed
    }

    /// The frame to draw now, marked as shown.
    pub fn frame(&mut self) -> Option<&VideoFrame> {
        let (frame, shown) = self.current.as_mut()?;
        if !*shown {
            *shown = true;
            self.stats.shown += 1;
        }
        Some(frame)
    }

    /// The frame to draw now, without marking it.
    pub fn peek(&self) -> Option<&VideoFrame> {
        self.current.as_ref().map(|(f, _)| f)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(audio) = &self.audio {
            audio.stop.store(true, Ordering::Relaxed);
        }
        self.closed.store(true, Ordering::Relaxed);
        self.ticking.store(false, Ordering::Relaxed);
        self.ticker.unpark();
        // Closing the channels ends the decoder and the relay.
        let (dead, _) = mpsc::channel();
        drop(std::mem::replace(&mut self.commands, dead));
        let (_, dead) = mpsc::channel();
        drop(std::mem::replace(&mut self.ready, dead));
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// WASAPI shared-mode output. Only [`Player::open`] starts it, and only when
/// [`audio_render_allowed`] is true.
mod audio_out {
    use std::sync::atomic::{AtomicU64, Ordering};

    use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

    use super::AudioShared;

    /// The sample rate of the playing clip, for the clock-to-sample conversion.
    pub(super) static RATE_HINT: AtomicU64 = AtomicU64::new(48_000);

    pub(super) fn run(
        shared: &AudioShared,
        pcm: &[f32],
        rate: u32,
        channels: u16,
    ) -> Result<(), Box<dyn std::error::Error>> {
        RATE_HINT.store(u64::from(rate), Ordering::Relaxed);
        let _ = wasapi::initialize_mta();
        let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
        let mut client = device.get_iaudioclient()?;
        let ch = usize::from(channels);
        let format = WaveFormat::new(32, 32, SampleType::Float, rate as usize, ch, None);
        let (period, _) = client.get_device_period()?;
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: period,
        };
        client.initialize_client(&format, Direction::Render, mode, None)?;
        let event = client.set_get_eventhandle()?;
        let render = client.get_audiorenderclient()?;
        let mut bytes = Vec::new();
        client.start_stream()?;
        while !shared.stop.load(Ordering::Relaxed) {
            if event.wait_for_event(200).is_err() {
                continue;
            }
            let frames = client.get_available_space_in_frames()? as usize;
            bytes.clear();
            let playing = shared.playing.load(Ordering::Relaxed);
            let cursor = shared.cursor.load(Ordering::Relaxed) as usize;
            for i in 0..frames * ch {
                let at = cursor * ch + i;
                let v = if playing {
                    pcm.get(at).copied().unwrap_or(0.0)
                } else {
                    0.0
                };
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            if playing {
                // Only advance if no seek replaced the cursor meanwhile.
                let _ = shared.cursor.compare_exchange(
                    cursor as u64,
                    (cursor + frames) as u64,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                );
            }
            render.write_to_device(&bytes, None)?;
        }
        client.stop_stream()?;
        Ok(())
    }
}
