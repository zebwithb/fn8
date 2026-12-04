use fn8_types::Ticks;

/// What happened to a captured frame when it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameDecision {
    /// The frame waits for the next tick.
    Pending,
    /// The frame waits for the next tick and replaces an older frame that also waited.
    /// The older frame is dropped: it is never encoded.
    ReplacesPending,
}

/// What to encode on a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickAction {
    /// Convert and encode the newest frame.
    New,
    /// No new frame arrived since the last tick: encode the last frame again.
    Repeat,
    /// No frame arrived yet since the start: encode nothing.
    Idle,
}

/// One output tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tick {
    /// Tick number since the start. Use it as the presentation timestamp (time base 1/fps).
    pub index: u64,
    /// QPC time of the tick.
    pub time: Ticks,
    /// What to encode.
    pub action: TickAction,
    /// Ticks that passed without encoding, because the caller came late.
    pub missed: u64,
}

/// Frame pacing on the QPC clock at a constant output frame rate.
///
/// A game can render more or fewer frames than the clip rate, and Windows.Graphics.Capture
/// sends frames only when the screen changes. The pacer turns this into exactly one output
/// frame per tick: the newest captured frame, or a repeat of the last one.
#[derive(Clone, Debug)]
pub struct Pacer {
    start: Ticks,
    fps: u32,
    next_index: u64,
    pending: bool,
    have_frame: bool,
}

impl Pacer {
    /// A pacer whose tick 0 is at `start`. `fps` must not be zero.
    pub fn new(start: Ticks, fps: u32) -> Pacer {
        assert!(fps > 0, "output fps must not be zero");
        Pacer {
            start,
            fps,
            next_index: 0,
            pending: false,
            have_frame: false,
        }
    }

    /// The output frame rate.
    pub fn fps(&self) -> u32 {
        self.fps
    }

    /// The QPC time of tick `index`, rounded down to 100 ns.
    pub fn tick_time(&self, index: u64) -> Ticks {
        let offset = i128::from(index) * i128::from(Ticks::PER_SECOND) / i128::from(self.fps);
        Ticks(self.start.0 + offset as i64)
    }

    /// The QPC time of the next tick that [`Pacer::on_tick`] reports.
    pub fn next_tick_time(&self) -> Ticks {
        self.tick_time(self.next_index)
    }

    /// Records the arrival of a captured frame.
    pub fn on_frame(&mut self) -> FrameDecision {
        if std::mem::replace(&mut self.pending, true) {
            FrameDecision::ReplacesPending
        } else {
            FrameDecision::Pending
        }
    }

    /// Reports the latest tick at or before `now`, or `None` if the next tick is still ahead.
    ///
    /// If `now` is more than one tick interval late, the ticks in between are skipped
    /// and counted in [`Tick::missed`].
    pub fn on_tick(&mut self, now: Ticks) -> Option<Tick> {
        if now < self.next_tick_time() {
            return None;
        }
        let elapsed = i128::from(now.0 - self.start.0);
        let due = (elapsed * i128::from(self.fps) / i128::from(Ticks::PER_SECOND)) as u64;
        // Rounding in `tick_time` can make `due` one less than `next_index`.
        let index = due.max(self.next_index);
        let missed = index - self.next_index;
        self.next_index = index + 1;

        let action = if std::mem::take(&mut self.pending) {
            self.have_frame = true;
            TickAction::New
        } else if self.have_frame {
            TickAction::Repeat
        } else {
            TickAction::Idle
        };
        Some(Tick {
            index,
            time: self.tick_time(index),
            action,
            missed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct Counts {
        new: u64,
        repeat: u64,
        idle: u64,
        dropped: u64,
        frames: u64,
        missed: u64,
    }

    /// Feeds frames at `source_fps` and ticks at 60 fps for one second, in time order.
    /// A frame and a tick at the same time: the frame comes first.
    fn simulate(source_fps: u32) -> (Counts, Vec<TickAction>) {
        let mut pacer = Pacer::new(Ticks(0), 60);
        let frame_time =
            |k: u64| Ticks((i128::from(k) * 10_000_000 / i128::from(source_fps)) as i64);
        let mut counts = Counts::default();
        let mut actions = Vec::new();
        let mut k = 0;
        for tick in 0..60 {
            let tick_time = pacer.tick_time(tick);
            while frame_time(k) <= tick_time {
                counts.frames += 1;
                if pacer.on_frame() == FrameDecision::ReplacesPending {
                    counts.dropped += 1;
                }
                k += 1;
            }
            let t = pacer.on_tick(tick_time).expect("tick is due");
            assert_eq!(t.index, tick);
            assert_eq!(t.time, tick_time);
            counts.missed += t.missed;
            match t.action {
                TickAction::New => counts.new += 1,
                TickAction::Repeat => counts.repeat += 1,
                TickAction::Idle => counts.idle += 1,
            }
            actions.push(t.action);
        }
        (counts, actions)
    }

    #[test]
    fn source_30fps_alternates_new_and_repeat() {
        let (counts, actions) = simulate(30);
        assert_eq!(
            counts,
            Counts {
                new: 30,
                repeat: 30,
                idle: 0,
                dropped: 0,
                frames: 30,
                missed: 0
            }
        );
        for (i, action) in actions.iter().enumerate() {
            let expected = if i.is_multiple_of(2) {
                TickAction::New
            } else {
                TickAction::Repeat
            };
            assert_eq!(*action, expected, "tick {i}");
        }
    }

    #[test]
    fn source_144fps_encodes_every_tick_and_drops_the_rest() {
        let (counts, actions) = simulate(144);
        // Frames k / 144 s with k = 0..=141 arrive by the last tick at 59 / 60 s.
        assert_eq!(
            counts,
            Counts {
                new: 60,
                repeat: 0,
                idle: 0,
                dropped: 82,
                frames: 142,
                missed: 0
            }
        );
        assert!(actions.iter().all(|&a| a == TickAction::New));
    }

    #[test]
    fn source_300fps_encodes_every_tick_and_drops_the_rest() {
        let (counts, actions) = simulate(300);
        // Frames k / 300 s with k = 0..=295 arrive by the last tick at 59 / 60 s.
        assert_eq!(
            counts,
            Counts {
                new: 60,
                repeat: 0,
                idle: 0,
                dropped: 236,
                frames: 296,
                missed: 0
            }
        );
        assert!(actions.iter().all(|&a| a == TickAction::New));
    }

    #[test]
    fn idle_until_first_frame() {
        let mut pacer = Pacer::new(Ticks(1_000), 60);
        assert_eq!(pacer.on_tick(Ticks(999)), None);
        assert_eq!(
            pacer.on_tick(Ticks(1_000)).unwrap().action,
            TickAction::Idle
        );
        assert_eq!(pacer.on_frame(), FrameDecision::Pending);
        let t = pacer.on_tick(pacer.next_tick_time()).unwrap();
        assert_eq!((t.index, t.action), (1, TickAction::New));
    }

    #[test]
    fn late_caller_skips_missed_ticks() {
        let mut pacer = Pacer::new(Ticks(0), 60);
        pacer.on_frame();
        assert_eq!(pacer.on_tick(Ticks(0)).unwrap().action, TickAction::New);
        // 3.5 intervals later: ticks 1 and 2 are missed, tick 3 is reported.
        let t = pacer.on_tick(Ticks(10_000_000 * 7 / 120)).unwrap();
        assert_eq!((t.index, t.missed, t.action), (3, 2, TickAction::Repeat));
        assert_eq!(t.time, pacer.tick_time(3));
        assert_eq!(pacer.on_tick(pacer.tick_time(4) - Ticks(1)), None);
    }

    #[test]
    fn tick_times_do_not_drift() {
        let pacer = Pacer::new(Ticks(5), 60);
        assert_eq!(pacer.tick_time(60), Ticks(5 + 10_000_000));
        assert_eq!(pacer.tick_time(3_600 * 60), Ticks(5 + 3_600 * 10_000_000));
        assert_eq!(pacer.tick_time(1), Ticks(5 + 166_666));
    }
}
