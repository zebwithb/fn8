//! The player of one clip with no window: the clock, the choice of the frame to show, seek,
//! the play rate and the sound. [`crate::Player`] puts it in a GPUI entity.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui::RenderImage;

use crate::PlayerError;
use crate::clock::{Monotonic, TimeSource, Timing};
use crate::decoder::{Command, Decoder, VideoFrame};
use crate::media::{ClipInfo, fit};
use crate::signal::Signal;
use crate::sound::{SoundOutput, SoundSource, SoundThread};

/// The counts of a player since it opened.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayStats {
    /// Frames that a draw showed.
    pub shown: u64,
    /// Frames that never showed: replaced before a draw, late when they arrived, or skipped
    /// by the decoder because they were late.
    pub dropped: u64,
    /// Frames that FFmpeg decoded.
    pub decoded: u64,
    /// Frames that the decoder scaled and made a GPUI image.
    pub converted: u64,
    /// Seeks that the decoder started (a newer seek replaces a seek that did not start).
    pub seeks: u64,
    /// The time in FFmpeg decode.
    pub decode_time: Duration,
    /// The time in the scale and the GPUI image.
    pub convert_time: Duration,
    /// The part of `convert_time` that wraps the scaled buffer as a GPUI image (no copy).
    pub image_time: Duration,
}

/// The frame on the screen.
struct Shown {
    frame: VideoFrame,
    /// True after a draw showed it.
    drawn: bool,
}

/// The sound of the player: the source and the output before the first play, then the
/// thread.
enum Sound {
    None,
    Ready(Box<dyn SoundSource>, Box<dyn SoundOutput>),
    Running(SoundThread),
}

/// The player of one clip with no window.
///
/// Decode runs on a thread of the player. While it plays, the decoder works ahead by a few
/// frames; paused, it decodes only the frame of a seek. Call [`Playback::advance`] once for
/// each draw, then draw [`Playback::image`].
pub struct Playback {
    info: ClipInfo,
    decoder: Decoder,
    timing: Arc<Timing>,
    time: Arc<dyn TimeSource>,
    wake: Arc<Signal>,
    sound: Sound,
    generation: u64,
    out: (u32, u32),
    playing: bool,
    rate: f64,
    current: Option<Shown>,
    pending: Option<VideoFrame>,
    retired: Vec<Arc<RenderImage>>,
    /// True after [`Playback::release`] until the next seek: the frames of the decoder are
    /// stale.
    released: bool,
    /// At the end the clip plays again from the start ([`Self::set_looping`]).
    looping: bool,
    shown: u64,
    dropped: u64,
}

impl Playback {
    /// Opens the clip at `path` for a picture area of `area` (width, height) pixels, paused at
    /// clip time 0. The decoder starts on the first frame at once.
    pub fn open(path: &Path, area: (u32, u32)) -> Result<Self, PlayerError> {
        Self::open_with(path, area, Arc::new(Monotonic::new()))
    }

    pub(crate) fn open_with(
        path: &Path,
        area: (u32, u32),
        time: Arc<dyn TimeSource>,
    ) -> Result<Self, PlayerError> {
        let timing = Arc::new(Timing::new(Arc::clone(&time)));
        let wake = Arc::new(Signal::default());
        let (decoder, info) = Decoder::spawn(path, Arc::clone(&timing), Arc::clone(&wake))?;
        let mut playback = Self {
            info,
            decoder,
            timing,
            time,
            wake,
            sound: Sound::None,
            generation: 0,
            out: (0, 0),
            playing: false,
            rate: 1.0,
            current: None,
            pending: None,
            retired: Vec::new(),
            released: false,
            looping: false,
            shown: 0,
            dropped: 0,
        };
        playback.resize(area);
        playback.seek(0.0);
        Ok(playback)
    }

    /// The facts of the clip.
    pub fn info(&self) -> &ClipInfo {
        &self.info
    }

    /// The length of the clip in seconds.
    pub fn duration(&self) -> f64 {
        self.info.duration
    }

    /// The clip time in seconds, from 0 to the length.
    pub fn position(&self) -> f64 {
        self.timing.position().clamp(0.0, self.info.duration)
    }

    /// True while the clip plays.
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The play rate (1.0 is the normal speed).
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// The size of the decoded pictures: the picture area, with the aspect ratio of the clip
    /// and never larger than the clip.
    pub fn picture_size(&self) -> (u32, u32) {
        self.out
    }

    /// Plays from the current position. At the end of the clip, play starts at 0.
    pub fn play(&mut self) {
        if self.playing {
            return;
        }
        if self.position() >= self.info.duration - self.info.frame_seconds() / 2.0 {
            self.seek(0.0);
        } else if self.released {
            // After `release`, the frames of the decoder are stale: a new seek starts here.
            self.seek(self.position());
        }
        self.playing = true;
        let position = self.position();
        if let Sound::Ready(..) = self.sound
            && let Sound::Ready(source, output) = std::mem::replace(&mut self.sound, Sound::None)
        {
            self.sound = Sound::Running(SoundThread::spawn(source, output, Arc::clone(&self.time)));
        }
        if let Sound::Running(thread) = &self.sound {
            thread.play(position, self.rate);
        }
        self.anchor(position);
        self.decoder.send(Command::Play(true));
    }

    /// Pauses. The picture and the position stay.
    pub fn pause(&mut self) {
        if !self.playing {
            return;
        }
        let position = self.position();
        self.playing = false;
        if let Sound::Running(thread) = &self.sound {
            thread.pause();
        }
        self.anchor(position);
        self.decoder.send(Command::Play(false));
    }

    /// Plays when paused, pauses when playing.
    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Moves to clip time `seconds`. The next picture is the frame at that time, exact to
    /// the frame. While the user drags, call it for each move: the newest seek wins.
    pub fn seek(&mut self, seconds: f64) {
        let seconds = seconds.clamp(0.0, self.info.duration);
        self.generation += 1;
        self.released = false;
        self.pending = None;
        // The frames in the queue belong to the old position.
        while self.decoder.frames.try_recv().is_ok() {}
        self.decoder.send(Command::Seek {
            seconds,
            generation: self.generation,
        });
        if self.playing
            && let Sound::Running(thread) = &self.sound
        {
            thread.play(seconds, self.rate);
        }
        self.anchor(seconds);
    }

    /// At the end of the clip, play from the start with no pause (`true`), or pause at the end
    /// (`false`, the default). A loop is a seek to 0: the first frame comes from the decoder.
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// Sets the play rate (1.0 is the normal speed). The sound source gets the new rate.
    pub fn set_rate(&mut self, rate: f64) {
        let rate = if rate.is_finite() && rate > 0.0 {
            rate
        } else {
            1.0
        };
        if rate == self.rate {
            return;
        }
        let position = self.position();
        self.rate = rate;
        if self.playing
            && let Sound::Running(thread) = &self.sound
        {
            thread.play(position, rate);
        }
        self.anchor(position);
    }

    /// Sets the picture area in pixels. When the size of the pictures changes, the next
    /// frames come at the new size; paused, the frame on the screen comes again at it. A
    /// player that gave its pictures back ([`Self::release`]) decodes none for a new size:
    /// only a seek or a play brings a picture back.
    pub fn set_area(&mut self, area: (u32, u32)) {
        if self.resize(area) && !self.playing && !self.released {
            self.seek(self.position());
        }
    }

    fn resize(&mut self, area: (u32, u32)) -> bool {
        let out = fit(self.info.width, self.info.height, area.0, area.1);
        if out == self.out {
            return false;
        }
        self.out = out;
        self.decoder.send(Command::Resize(out.0, out.1));
        true
    }

    /// Plays `source` through `output` from the next play on. The output opens on the first
    /// play, and the frames that it plays become the clock of the picture.
    pub fn set_sound(&mut self, source: Box<dyn SoundSource>, output: Box<dyn SoundOutput>) {
        let position = self.position();
        self.sound = Sound::Ready(source, output);
        if self.playing {
            self.playing = false;
            self.play();
        }
        self.anchor(position);
    }

    /// Plays no sound from now on, and closes the output.
    pub fn clear_sound(&mut self) {
        let position = self.position();
        self.sound = Sound::None;
        self.anchor(position);
    }

    /// Starts a new clock anchor at `position`: on the sound clock when the sound plays.
    fn anchor(&self, position: f64) {
        let sound = match &self.sound {
            Sound::Running(thread) if !thread.clock().failed() => Some(Arc::clone(thread.clock())),
            _ => None,
        };
        self.timing.set(self.playing, position, self.rate, sound);
    }

    /// Takes the frames that are due now. Returns true when the picture changed. Call it
    /// once for each draw, before [`Playback::image`].
    pub fn advance(&mut self) -> bool {
        if let Sound::Running(thread) = &self.sound
            && thread.clock().failed()
        {
            // The sound output stopped: the picture goes on with the monotonic clock.
            let position = self.position();
            self.sound = Sound::None;
            self.anchor(position);
        }
        let position = self.timing.position();
        if self.playing && position >= self.info.duration {
            // A clip shorter than 1 frame time (a damaged file) does not loop: each window
            // frame would seek again.
            if self.looping && self.info.duration > self.info.frame_seconds() {
                // The loop: the play goes on from the start, with no pause.
                self.seek(0.0);
            } else {
                self.pause();
            }
        }
        let position = self.timing.position();
        let frame = self.info.frame_seconds();
        let due = position.min(self.info.duration) + frame / 2.0;
        let mut changed = false;
        while let Some(next) = self.next_frame() {
            let first = self
                .current
                .as_ref()
                .is_none_or(|c| c.frame.generation != self.generation);
            if !first && next.time > due {
                self.pending = Some(next);
                break;
            }
            if !first && self.playing && next.time + frame <= due {
                // Late: the frame after it is due already. Never shown late.
                self.dropped += 1;
                continue;
            }
            if let Some(old) = self.current.replace(Shown {
                frame: next,
                drawn: false,
            }) {
                if old.drawn {
                    self.retired.push(old.frame.image);
                } else if old.frame.generation == self.generation {
                    self.dropped += 1;
                }
            }
            changed = true;
        }
        changed
    }

    /// The next frame of the current seek from the queue.
    fn next_frame(&mut self) -> Option<VideoFrame> {
        if let Some(frame) = self.pending.take() {
            return Some(frame);
        }
        while let Ok(frame) = self.decoder.frames.try_recv() {
            if frame.generation == self.generation {
                return Some(frame);
            }
        }
        None
    }

    /// True when a new frame is due, or the clip reached its end: then a draw changes the
    /// picture. It takes no frame.
    pub fn needs_draw(&mut self) -> bool {
        if self.playing && self.timing.position() >= self.info.duration {
            return true;
        }
        if self.pending.is_none() {
            self.pending = self.next_frame();
        }
        let due = self.timing.position() + self.info.frame_seconds() / 2.0;
        let first = self
            .current
            .as_ref()
            .is_none_or(|c| c.frame.generation != self.generation);
        self.pending
            .as_ref()
            .is_some_and(|next| first || next.time <= due)
    }

    /// The picture to draw now. The player counts it as shown.
    pub fn image(&mut self) -> Option<Arc<RenderImage>> {
        let shown = self.current.as_mut()?;
        if !shown.drawn {
            shown.drawn = true;
            self.shown += 1;
        }
        Some(Arc::clone(&shown.frame.image))
    }

    /// The clip time of the picture on the screen.
    pub fn image_time(&self) -> Option<f64> {
        self.current.as_ref().map(|c| c.frame.time)
    }

    /// The pictures that a draw showed and that left the screen since the last call. The
    /// window must drop them from the image atlas of the GPU (`App::drop_image`).
    pub fn take_retired(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.retired)
    }

    /// Pauses and gives back each picture that the player holds: the picture on the screen,
    /// the next picture, the pictures in the queue of the decoder, and the pictures that left
    /// the screen and wait for their drop. The window must drop each of them from the image
    /// atlas of the GPU (`App::drop_image`); [`crate::Player::release_pictures`] does that.
    ///
    /// After the call the player holds no picture and takes none from the decoder: a frame
    /// that the decoder still sends is stale. The next [`Playback::seek`] or
    /// [`Playback::play`] brings a picture back.
    pub fn release(&mut self) -> Vec<Arc<RenderImage>> {
        self.pause();
        // A new generation with no seek: each frame on its way from the decoder is stale.
        self.generation += 1;
        self.released = true;
        let mut pictures = std::mem::take(&mut self.retired);
        pictures.extend(self.current.take().map(|shown| shown.frame.image));
        pictures.extend(self.pending.take().map(|frame| frame.image));
        pictures.extend(self.decoder.frames.try_iter().map(|frame| frame.image));
        pictures
    }

    /// The pictures that the player holds: on the screen, next, waiting for their drop, and
    /// in the queue of the decoder.
    #[cfg(test)]
    pub(crate) fn held_pictures(&self) -> usize {
        self.retired.len()
            + usize::from(self.current.is_some())
            + usize::from(self.pending.is_some())
            + self.decoder.frames.len()
    }

    /// The counts since the player opened.
    pub fn stats(&self) -> PlayStats {
        let c = &self.decoder.counters;
        let skipped = c.skipped.load(Ordering::Relaxed);
        PlayStats {
            shown: self.shown,
            dropped: self.dropped + skipped,
            decoded: c.decoded.load(Ordering::Relaxed),
            converted: c.converted.load(Ordering::Relaxed),
            seeks: c.seeks.load(Ordering::Relaxed),
            decode_time: Duration::from_nanos(c.decode_ns.load(Ordering::Relaxed)),
            convert_time: Duration::from_nanos(c.convert_ns.load(Ordering::Relaxed)),
            image_time: Duration::from_nanos(c.image_ns.load(Ordering::Relaxed)),
        }
    }

    /// The signal that the first frame of a seek is ready.
    pub(crate) fn wake(&self) -> &Arc<Signal> {
        &self.wake
    }

    /// The picture on the screen, not counted as shown.
    #[cfg(test)]
    pub(crate) fn current_image(&self) -> Option<Arc<RenderImage>> {
        self.current.as_ref().map(|c| Arc::clone(&c.frame.image))
    }

    /// The queue of the decoder, for tests that take the frames themselves.
    #[cfg(test)]
    pub(crate) fn decoder_frames(&self) -> &crossbeam_channel::Receiver<VideoFrame> {
        &self.decoder.frames
    }

    /// Waits until the decoder thread rests: it waits for a command, or its queue is full.
    #[cfg(test)]
    pub(crate) fn settle(&self) {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !self.decoder.resting() {
            assert!(
                std::time::Instant::now() < until,
                "the decoder did not settle"
            );
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    /// Waits until the sound thread reported the clock at the current time.
    #[cfg(test)]
    pub(crate) fn settle_sound(&self) {
        if let Sound::Running(thread) = &self.sound {
            let now = self.time.now();
            let until = std::time::Instant::now() + Duration::from_secs(10);
            while thread.clock().stamp() < now {
                assert!(
                    std::time::Instant::now() < until,
                    "the sound did not report"
                );
                std::thread::sleep(Duration::from_micros(200));
            }
        }
    }
}
