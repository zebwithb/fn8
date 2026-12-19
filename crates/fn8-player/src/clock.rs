//! The play clock: with sound, the frames that the sound output played; with no sound, a
//! monotonic clock. The picture follows it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// A monotonic time in seconds.
pub(crate) trait TimeSource: Send + Sync + 'static {
    /// Seconds since a fixed start.
    fn now(&self) -> f64;
}

/// The monotonic clock of the system.
pub(crate) struct Monotonic(Instant);

impl Monotonic {
    /// A clock that starts now.
    pub(crate) fn new() -> Self {
        Self(Instant::now())
    }
}

impl TimeSource for Monotonic {
    fn now(&self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }
}

/// Between two reports of the sound output, the clock runs on the monotonic clock for at
/// most this long, so that it does not move in steps of one device period.
const MAX_INTERPOLATION: f64 = 0.1;

/// The clock of the sound output: the frames that it played, reported by the sound thread.
pub(crate) struct SoundClock {
    time: Arc<dyn TimeSource>,
    sample_rate: f64,
    played: AtomicU64,
    /// `f64` bits: the time of the last report.
    stamp: AtomicU64,
    running: AtomicBool,
    failed: AtomicBool,
    /// `f64` bits: the last value of [`SoundClock::seconds`], so that it never goes back.
    last: AtomicU64,
}

impl SoundClock {
    /// A clock for a sound of `sample_rate` frames for each second.
    pub(crate) fn new(time: Arc<dyn TimeSource>, sample_rate: u32) -> Self {
        Self {
            time,
            sample_rate: f64::from(sample_rate.max(1)),
            played: AtomicU64::new(0),
            stamp: AtomicU64::new(0f64.to_bits()),
            running: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            last: AtomicU64::new(0f64.to_bits()),
        }
    }

    /// Reports that the output played `played` frames in total and runs or stands.
    pub(crate) fn report(&self, played: u64, running: bool) {
        self.played.store(played, Ordering::Release);
        self.stamp
            .store(self.time.now().to_bits(), Ordering::Release);
        self.running.store(running, Ordering::Release);
    }

    /// Reports that the output stopped for good.
    pub(crate) fn fail(&self) {
        self.running.store(false, Ordering::Release);
        self.failed.store(true, Ordering::Release);
    }

    /// True after the output stopped for good.
    pub(crate) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// The time of the sound in seconds: the played frames, plus the time since the last
    /// report while the output runs. It never goes back.
    pub(crate) fn seconds(&self) -> f64 {
        let played = self.played.load(Ordering::Acquire) as f64 / self.sample_rate;
        let mut seconds = played;
        if self.running.load(Ordering::Acquire) {
            let stamp = f64::from_bits(self.stamp.load(Ordering::Acquire));
            seconds += (self.time.now() - stamp).clamp(0.0, MAX_INTERPOLATION);
        }
        // The bits of a positive `f64` order like the value.
        let previous = self.last.fetch_max(seconds.to_bits(), Ordering::AcqRel);
        seconds.max(f64::from_bits(previous))
    }

    /// The time of the last report, for tests that wait for the sound thread.
    #[cfg(test)]
    pub(crate) fn stamp(&self) -> f64 {
        f64::from_bits(self.stamp.load(Ordering::Acquire))
    }
}

/// The anchor of the clip time: at clock time `at`, the clip was at `position` and moved
/// at `rate` while `playing`.
#[derive(Clone)]
struct Anchor {
    playing: bool,
    position: f64,
    at: f64,
    rate: f64,
    sound: Option<Arc<SoundClock>>,
}

/// The clip time of the player, shared with the decoder thread so that it can skip a late
/// frame.
pub(crate) struct Timing {
    time: Arc<dyn TimeSource>,
    anchor: Mutex<Anchor>,
}

impl Timing {
    /// A paused clock at clip time 0.
    pub(crate) fn new(time: Arc<dyn TimeSource>) -> Self {
        Self {
            time,
            anchor: Mutex::new(Anchor {
                playing: false,
                position: 0.0,
                at: 0.0,
                rate: 1.0,
                sound: None,
            }),
        }
    }

    fn clock(&self, sound: Option<&Arc<SoundClock>>) -> f64 {
        sound.map_or_else(|| self.time.now(), |s| s.seconds())
    }

    fn position_of(&self, a: &Anchor) -> f64 {
        if a.playing {
            a.position + (self.clock(a.sound.as_ref()) - a.at) * a.rate
        } else {
            a.position
        }
    }

    /// The clip time in seconds, not limited to the length of the clip.
    pub(crate) fn position(&self) -> f64 {
        let a = self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        self.position_of(&a)
    }

    /// Starts a new anchor: the clip is at `position` now and moves at `rate` while
    /// `playing`, on the clock of `sound` when there is one.
    pub(crate) fn set(
        &self,
        playing: bool,
        position: f64,
        rate: f64,
        sound: Option<Arc<SoundClock>>,
    ) {
        let at = self.clock(sound.as_ref());
        *self.anchor.lock().unwrap_or_else(PoisonError::into_inner) = Anchor {
            playing,
            position,
            at,
            rate,
            sound,
        };
    }

    /// True when a frame at clip time `time` comes too late to be shown: while playing, the
    /// frame after it (`frame` seconds later) is due already.
    pub(crate) fn is_late(&self, time: f64, frame: f64) -> bool {
        let a = self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        a.playing && self.position_of(&a) + frame / 2.0 >= time + frame
    }
}

#[cfg(test)]
pub(crate) mod manual {
    //! A time source that the test moves by hand.

    use std::sync::atomic::{AtomicU64, Ordering};

    use super::TimeSource;

    /// A time in seconds that changes only when the test calls [`ManualTime::advance`].
    #[derive(Default)]
    pub(crate) struct ManualTime(AtomicU64);

    impl ManualTime {
        /// Moves the time `seconds` forward.
        pub(crate) fn advance(&self, seconds: f64) {
            let now = self.now() + seconds;
            self.0.store(now.to_bits(), Ordering::Release);
        }
    }

    impl TimeSource for ManualTime {
        fn now(&self) -> f64 {
            f64::from_bits(self.0.load(Ordering::Acquire))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::manual::ManualTime;
    use super::{SoundClock, TimeSource, Timing};

    #[test]
    fn the_sound_clock_interpolates_and_never_goes_back() {
        let time = Arc::new(ManualTime::default());
        let clock = SoundClock::new(time.clone(), 48_000);
        clock.report(48_000, true);
        assert_eq!(clock.seconds(), 1.0);
        time.advance(0.01);
        assert!((clock.seconds() - 1.01).abs() < 1e-9);
        time.advance(1.0);
        assert!(
            (clock.seconds() - 1.1).abs() < 1e-9,
            "interpolation is capped"
        );
        // The device reports less than the clock showed: the clock stands, it does not go back.
        clock.report(48_000 + 480, true);
        assert!((clock.seconds() - 1.1).abs() < 1e-9);
    }

    #[test]
    fn the_position_follows_the_rate_and_the_pause() {
        let time = Arc::new(ManualTime::default());
        let timing = Timing::new(time.clone());
        timing.set(true, 2.0, 0.5, None);
        time.advance(2.0);
        assert!((timing.position() - 3.0).abs() < 1e-9);
        timing.set(false, timing.position(), 0.5, None);
        time.advance(5.0);
        assert!((timing.position() - 3.0).abs() < 1e-9);
        assert!(time.now() > 0.0);
    }
}
