//! The decoder thread: FFmpeg decode on the CPU, scale to the size of the picture area,
//! and a GPUI image for each frame. It decodes ahead only while the player plays; paused,
//! it decodes only the frame of a seek and then waits for a command.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use crossbeam_channel::{Receiver, Select, Sender, TryRecvError};
use gpui::RenderImage;
use rsmpeg::avutil::AVFrame;

use crate::PlayerError;
use crate::clock::Timing;
use crate::media::{ClipInfo, Scaler, VideoDecoder};
use crate::picture::Picture;
use crate::signal::Signal;

/// Frames that the decoder may hold ready ahead of the clock.
pub(crate) const QUEUE: usize = 3;

/// One decoded frame for the picture.
pub(crate) struct VideoFrame {
    /// The clip time of the frame in seconds.
    pub(crate) time: f64,
    /// The seek that made it. Frames of an older seek are stale.
    pub(crate) generation: u64,
    /// The picture.
    pub(crate) image: Arc<RenderImage>,
}

/// A command to the decoder thread.
pub(crate) enum Command {
    /// Decode the frame at clip time `seconds`, exact to the frame. Newer seeks replace
    /// older ones that did not start or finish.
    Seek {
        /// The clip time.
        seconds: f64,
        /// The number of the seek; its frames carry it.
        generation: u64,
    },
    /// Decode ahead (true) or stop after the current seek (false).
    Play(bool),
    /// The size of the next pictures.
    Resize(u32, u32),
}

/// The counters of the decoder thread.
#[derive(Default)]
pub(crate) struct Counters {
    /// Frames out of FFmpeg.
    pub(crate) decoded: AtomicU64,
    /// Frames scaled and made a GPUI image.
    pub(crate) converted: AtomicU64,
    /// Frames that came too late and were not scaled.
    pub(crate) skipped: AtomicU64,
    /// Nanoseconds in FFmpeg decode.
    pub(crate) decode_ns: AtomicU64,
    /// Nanoseconds in the scale and the GPUI image.
    pub(crate) convert_ns: AtomicU64,
    /// Nanoseconds in the GPUI image alone (a part of `convert_ns`).
    pub(crate) image_ns: AtomicU64,
    /// Seeks that the thread started.
    pub(crate) seeks: AtomicU64,
}

/// The decoder thread of one clip.
pub(crate) struct Decoder {
    commands: Option<Sender<Command>>,
    /// The decoded frames, at most [`QUEUE`].
    pub(crate) frames: Receiver<VideoFrame>,
    /// The counters.
    pub(crate) counters: Arc<Counters>,
    /// The commands that the thread took when it began to wait for the next one, or
    /// `u64::MAX` while it works (tests wait for it).
    #[cfg(test)]
    rest: Arc<AtomicU64>,
    /// The commands sent.
    #[cfg(test)]
    sent: AtomicU64,
    thread: Option<JoinHandle<()>>,
}

impl Decoder {
    /// Opens `path` on a new thread. Returns the facts of the clip after the decoder opened.
    pub(crate) fn spawn(
        path: &Path,
        timing: Arc<Timing>,
        wake: Arc<Signal>,
    ) -> Result<(Self, ClipInfo), PlayerError> {
        let (commands, command_rx) = crossbeam_channel::unbounded();
        let (frame_tx, frames) = crossbeam_channel::bounded(QUEUE);
        let (opened_tx, opened) = crossbeam_channel::bounded(1);
        let counters = Arc::new(Counters::default());
        let rest = Arc::new(AtomicU64::new(u64::MAX));
        let thread = {
            let path: PathBuf = path.to_path_buf();
            let counters = Arc::clone(&counters);
            let rest = Arc::clone(&rest);
            std::thread::Builder::new()
                .name("fn8-player-video".into())
                .spawn(move || {
                    let dec = match VideoDecoder::open(&path) {
                        Ok(dec) => {
                            let _ = opened_tx.send(Ok(dec.info.clone()));
                            dec
                        }
                        Err(e) => {
                            let _ = opened_tx.send(Err(e));
                            return;
                        }
                    };
                    let mut worker = Worker {
                        frame_seconds: dec.info.frame_seconds(),
                        dec,
                        scaler: Scaler::new(),
                        picture: Picture::new(),
                        out: (2, 2),
                        generation: 0,
                        woken: 0,
                        playing: false,
                        current: None,
                        ahead: None,
                        eof: false,
                        lost: true,
                        closed: false,
                        commands: command_rx,
                        frames: frame_tx,
                        timing,
                        wake,
                        counters,
                        rest,
                        received: 0,
                    };
                    if let Err(e) = worker.run() {
                        tracing::warn!("player video decoder stopped: {e}");
                    }
                })
                .map_err(|e| PlayerError::Ffmpeg {
                    what: "start the decoder thread",
                    detail: e.to_string(),
                })?
        };
        let info = opened.recv().unwrap_or(Err(PlayerError::Ffmpeg {
            what: "open the decoder",
            detail: "the decoder thread stopped".into(),
        }));
        let decoder = Self {
            commands: Some(commands),
            frames,
            counters,
            #[cfg(test)]
            rest,
            #[cfg(test)]
            sent: AtomicU64::new(0),
            thread: Some(thread),
        };
        Ok((decoder, info?))
    }

    /// Sends `command` to the thread.
    pub(crate) fn send(&self, command: Command) {
        #[cfg(test)]
        self.sent.fetch_add(1, Ordering::AcqRel);
        if let Some(commands) = &self.commands {
            // A closed channel means that the thread stopped after an error it logged.
            let _ = commands.send(command);
        }
    }

    /// True when the thread rests: it took each command and waits for the next, or its
    /// queue is full.
    #[cfg(test)]
    pub(crate) fn resting(&self) -> bool {
        self.rest.load(Ordering::Acquire) == self.sent.load(Ordering::Acquire)
            || self.frames.is_full()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // A closed command channel ends the thread, also while it waits to send a frame.
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A decoded frame with its time in ticks.
type Decoded = (i64, AVFrame);

/// A seek that waits: the clip time and the generation.
type Seek = (f64, u64);

struct Worker {
    dec: VideoDecoder,
    scaler: Scaler,
    picture: Picture,
    frame_seconds: f64,
    out: (u32, u32),
    generation: u64,
    /// The last generation whose first frame woke the window.
    woken: u64,
    playing: bool,
    /// The last frame taken from the decoder (sent or skipped).
    current: Option<Decoded>,
    /// A frame out of the decoder that comes after `current`.
    ahead: Option<Decoded>,
    eof: bool,
    /// True when `current` and `ahead` do not tell the position of the decoder.
    lost: bool,
    closed: bool,
    commands: Receiver<Command>,
    frames: Sender<VideoFrame>,
    timing: Arc<Timing>,
    wake: Arc<Signal>,
    counters: Arc<Counters>,
    /// The commands taken when the thread began to wait (see [`Decoder`]).
    rest: Arc<AtomicU64>,
    /// The commands taken.
    received: u64,
}

impl Worker {
    fn run(&mut self) -> Result<(), PlayerError> {
        let mut seek: Option<Seek> = None;
        while !self.closed {
            if seek.is_none() && (!self.playing || self.eof) {
                // Nothing to do: wait for a command, with no timer.
                self.rest.store(self.received, Ordering::Release);
                let command = self.commands.recv();
                self.rest.store(u64::MAX, Ordering::Release);
                match command {
                    Ok(c) => self.apply(c, &mut seek),
                    Err(_) => return Ok(()),
                }
            }
            self.drain(&mut seek);
            if self.closed {
                break;
            }
            if let Some((seconds, generation)) = seek.take() {
                self.generation = generation;
                seek = self.seek(seconds)?;
            } else if self.playing && !self.eof {
                seek = self.play_one()?;
            }
        }
        Ok(())
    }

    fn apply(&mut self, command: Command, seek: &mut Option<Seek>) {
        self.received += 1;
        match command {
            Command::Seek {
                seconds,
                generation,
            } => *seek = Some((seconds, generation)),
            Command::Play(on) => self.playing = on,
            Command::Resize(w, h) => self.out = (w, h),
        }
    }

    /// Applies the waiting commands. Only the newest seek stays.
    fn drain(&mut self, seek: &mut Option<Seek>) {
        loop {
            match self.commands.try_recv() {
                Ok(c) => self.apply(c, seek),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    return;
                }
            }
        }
    }

    /// A newer seek or the close, checked between two frames of a seek.
    fn interrupted(&mut self) -> Option<Seek> {
        let mut seek = None;
        self.drain(&mut seek);
        seek
    }

    fn decode(&mut self) -> Result<Option<Decoded>, PlayerError> {
        if let Some(frame) = self.ahead.take() {
            return Ok(Some(frame));
        }
        let started = Instant::now();
        let frame = self.dec.next()?;
        self.counters
            .decode_ns
            .fetch_add(elapsed_ns(started), Ordering::Relaxed);
        match frame {
            Some(frame) => {
                self.counters.decoded.fetch_add(1, Ordering::Relaxed);
                Ok(Some((self.dec.pts(&frame), frame)))
            }
            None => {
                self.eof = true;
                Ok(None)
            }
        }
    }

    /// Sends the frame at clip time `seconds`: the last frame that starts at or before it
    /// (the first frame for a time before it). Returns a newer seek that interrupted it.
    fn seek(&mut self, seconds: f64) -> Result<Option<Seek>, PlayerError> {
        self.counters.seeks.fetch_add(1, Ordering::Relaxed);
        let target = self.dec.ticks(seconds);
        // The frame on hand already covers the time: a new size, or a seek inside the frame.
        if !self.lost
            && let Some((pts, frame)) = &self.current
            && *pts <= target
            && self
                .ahead
                .as_ref()
                .map_or(self.eof, |(next, _)| target < *next)
        {
            let decoded = (*pts, frame.clone());
            return self.send(decoded);
        }
        // Decode on from here when no key frame lies between here and the target; else
        // seek the file to the key frame before the target.
        let forward = !self.lost
            && self.current.as_ref().is_some_and(|(pts, _)| *pts <= target)
            && self
                .dec
                .key_frame_before(target)
                .zip(self.current.as_ref())
                .is_some_and(|(key, (pts, _))| key <= *pts);
        let mut held = if forward {
            self.current.take()
        } else {
            self.dec.seek(target)?;
            self.current = None;
            self.ahead = None;
            self.eof = false;
            None
        };
        // Until the end of this seek, the position is not known if it stops early.
        self.lost = true;
        loop {
            if let Some(newer) = self.interrupted() {
                return Ok(Some(newer));
            }
            if self.closed {
                return Ok(None);
            }
            match self.decode()? {
                None => break,
                Some(frame) if frame.0 <= target => held = Some(frame),
                Some(frame) => {
                    self.ahead = Some(frame);
                    break;
                }
            }
        }
        self.lost = false;
        match held.or_else(|| self.ahead.take()) {
            Some(frame) => self.send(frame),
            None => Ok(None),
        }
    }

    /// Decodes and sends the next frame while playing, or skips it when it is late.
    fn play_one(&mut self) -> Result<Option<Seek>, PlayerError> {
        let Some(frame) = self.decode()? else {
            return Ok(None);
        };
        let time = self.dec.seconds(frame.0);
        if self.timing.is_late(time, self.frame_seconds) {
            self.counters.skipped.fetch_add(1, Ordering::Relaxed);
            self.current = Some(frame);
            return Ok(None);
        }
        self.send(frame)
    }

    /// Scales `frame`, makes it a GPUI image, and puts it in the queue. Returns a newer seek
    /// that came while the queue was full; the frame is then dropped.
    fn send(&mut self, mut frame: Decoded) -> Result<Option<Seek>, PlayerError> {
        let started = Instant::now();
        let (w, h) = self.out;
        let pixels = self.picture.pixels_mut(w, h);
        self.scaler.scale(&mut frame.1, w, h, pixels)?;
        let scaled = Instant::now();
        let image = self.picture.make_image()?;
        self.counters
            .image_ns
            .fetch_add(elapsed_ns(scaled), Ordering::Relaxed);
        self.counters.converted.fetch_add(1, Ordering::Relaxed);
        self.counters
            .convert_ns
            .fetch_add(elapsed_ns(started), Ordering::Relaxed);
        let mut message = Some(VideoFrame {
            time: self.dec.seconds(frame.0),
            generation: self.generation,
            image,
        });
        self.current = Some(frame);
        while let Some(m) = message.take() {
            let mut select = Select::new();
            let send = select.send(&self.frames);
            let recv = select.recv(&self.commands);
            let op = select.select();
            if op.index() == send {
                if op.send(&self.frames, m).is_err() {
                    self.closed = true;
                    return Ok(None);
                }
            } else {
                debug_assert_eq!(op.index(), recv);
                let mut seek = None;
                match op.recv(&self.commands) {
                    Ok(c) => self.apply(c, &mut seek),
                    Err(_) => {
                        self.closed = true;
                        return Ok(None);
                    }
                }
                if seek.is_some() {
                    return Ok(seek);
                }
                message = Some(m);
            }
        }
        if self.woken != self.generation {
            // The first frame of a seek: the window may wait for it while paused.
            self.woken = self.generation;
            self.wake.notify();
        }
        Ok(None)
    }
}

fn elapsed_ns(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX)
}
