//! The health check of the running buffer (`docs/workplan/WP-R3.md`, item 4): "make sure it is
//! running". While the state is Buffering, the ring must get video packets. Pure logic with a
//! fake clock in the tests: the main loop feeds it what the ring holds at each video check.
//!
//! - No fresh video packet for [`STALL_AFTER`] while fn8 expects packets: restart the buffer
//!   once ([`Verdict::Restart`]).
//! - Another stall within [`STEADY_AFTER`] of that restart: stop the buffer and show the
//!   error ([`Verdict::Fail`]).
//! - After [`STEADY_AFTER`] of packets, a later stall gets one restart again.
//!
//! A window capture that waits for its first frame while the game is not in front does not
//! count: a minimized game draws nothing, and the recorder switches such a capture to the
//! monitor on its own (`recorder::WINDOW_NO_FRAMES`).

use std::time::{Duration, Instant};

use fn8_types::ipc::BufferHealth;

/// No fresh video packet for this long is a stall.
pub const STALL_AFTER: Duration = Duration::from_secs(5);
/// Packets for this long after a restart: the next stall gets a restart again.
pub const STEADY_AFTER: Duration = Duration::from_secs(60);

/// What the main loop must do after one check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing.
    Fine,
    /// Start the buffer again (the reason), then call [`Watchdog::restarted`].
    Restart(String),
    /// Stop the buffer and show the error state with the reason.
    Fail(String),
}

/// Watches one buffer, across its restarts.
#[derive(Clone, Debug)]
pub struct Watchdog {
    /// The last check with a fresh packet, or the start, or the last check that did not
    /// expect packets.
    last_good: Instant,
    /// A fresh packet came since the start or the last restart.
    got_packets: bool,
    /// The restart and its reason, until [`STEADY_AFTER`] of packets.
    restart: Option<(Instant, String)>,
}

impl Watchdog {
    /// A watchdog for a buffer that started at `now`.
    pub fn new(now: Instant) -> Watchdog {
        Watchdog {
            last_good: now,
            got_packets: false,
            restart: None,
        }
    }

    /// One check at `now`. `fresh`: the ring holds a video packet of the last seconds.
    /// `expect`: fn8 expects packets now (false while a window capture waits for its first
    /// frame and the game is not in front).
    pub fn check(&mut self, now: Instant, fresh: bool, expect: bool) -> Verdict {
        if fresh {
            self.last_good = now;
            self.got_packets = true;
            if self
                .restart
                .as_ref()
                .is_some_and(|(at, _)| now.saturating_duration_since(*at) >= STEADY_AFTER)
            {
                self.restart = None;
            }
            return Verdict::Fine;
        }
        if !expect {
            self.last_good = now;
            return Verdict::Fine;
        }
        if now.saturating_duration_since(self.last_good) < STALL_AFTER {
            return Verdict::Fine;
        }
        let reason = format!("no video packet for {} s", STALL_AFTER.as_secs());
        if self.restart.is_some() {
            Verdict::Fail(format!("{reason} after a restart"))
        } else {
            Verdict::Restart(reason)
        }
    }

    /// The buffer started again at `now` because of `reason` (a [`Verdict::Restart`]).
    pub fn restarted(&mut self, now: Instant, reason: String) {
        self.last_good = now;
        self.got_packets = false;
        self.restart = Some((now, reason));
    }

    /// The health for `Status.health`: `restarting` from the restart until the new buffer
    /// gives video (the main loop sets the state before the restart starts).
    pub fn health(&self) -> BufferHealth {
        match (&self.restart, self.got_packets) {
            (Some((_, reason)), false) => BufferHealth::Restarting {
                reason: reason.clone(),
            },
            (None, false) => BufferHealth::Starting,
            (_, true) => BufferHealth::Ok,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(500);

    /// Runs checks every 0.5 s from `from` for `span` with the same inputs. Returns the
    /// first verdict that is not `Fine`, with its time, and the time after the last check.
    fn run(
        dog: &mut Watchdog,
        from: Instant,
        span: Duration,
        fresh: bool,
        expect: bool,
    ) -> (Option<(Instant, Verdict)>, Instant) {
        let mut now = from;
        while now < from + span {
            now += STEP;
            let verdict = dog.check(now, fresh, expect);
            if verdict != Verdict::Fine {
                return (Some((now, verdict)), now);
            }
        }
        (None, now)
    }

    /// Acceptance 3: a pipeline that stops giving packets is restarted once after 5 s, and
    /// goes to the error state with a reason after a second stall.
    #[test]
    fn a_stall_restarts_once_after_5_s_and_a_second_stall_fails() {
        let start = Instant::now();
        let mut dog = Watchdog::new(start);
        assert_eq!(dog.health(), BufferHealth::Starting);
        let (verdict, now) = run(&mut dog, start, Duration::from_secs(10), true, true);
        assert_eq!(verdict, None);
        assert_eq!(dog.health(), BufferHealth::Ok);

        // The packets stop: no restart before 5 s, the restart at 5 s.
        let stalled = now;
        let (verdict, now) = run(&mut dog, stalled, Duration::from_secs(30), false, true);
        let (at, verdict) = verdict.expect("a restart");
        assert_eq!(verdict, Verdict::Restart("no video packet for 5 s".into()));
        assert_eq!(at - stalled, STALL_AFTER);

        dog.restarted(now, "no video packet for 5 s".into());
        assert_eq!(
            dog.health(),
            BufferHealth::Restarting {
                reason: "no video packet for 5 s".into()
            }
        );
        let (verdict, now) = run(&mut dog, now, Duration::from_secs(3), true, true);
        assert_eq!(verdict, None);
        assert_eq!(dog.health(), BufferHealth::Ok);

        // The second stall: the error, with the reason.
        let stalled = now;
        let (verdict, _) = run(&mut dog, stalled, Duration::from_secs(30), false, true);
        let (at, verdict) = verdict.expect("a failure");
        assert_eq!(
            verdict,
            Verdict::Fail("no video packet for 5 s after a restart".into())
        );
        assert_eq!(at - stalled, STALL_AFTER);
    }

    /// A restart that gives no packet at all also fails after 5 s.
    #[test]
    fn a_restart_without_packets_fails_after_5_s() {
        let start = Instant::now();
        let mut dog = Watchdog::new(start);
        let (verdict, now) = run(&mut dog, start, Duration::from_secs(30), false, true);
        assert!(matches!(verdict, Some((_, Verdict::Restart(_)))));
        dog.restarted(now, "no video packet for 5 s".into());
        let (verdict, _) = run(&mut dog, now, Duration::from_secs(30), false, true);
        let (at, verdict) = verdict.expect("a failure");
        assert!(matches!(verdict, Verdict::Fail(_)));
        assert_eq!(at - now, STALL_AFTER);
    }

    /// Acceptance 3: a pipeline that gives packets is never restarted, also over hours, and
    /// gaps shorter than 5 s do not count.
    #[test]
    fn a_pipeline_with_packets_is_never_restarted() {
        let start = Instant::now();
        let mut dog = Watchdog::new(start);
        let mut now = start;
        for i in 0..(4 * 3600 * 2) {
            now += STEP;
            // A gap of 4.5 s once a minute.
            let fresh = i % 120 >= 9;
            assert_eq!(dog.check(now, fresh, true), Verdict::Fine, "at check {i}");
        }
        assert_eq!(dog.health(), BufferHealth::Ok);
    }

    /// The time while fn8 expects no packets (a window capture of a game that is not in
    /// front waits for its first frame) does not count.
    #[test]
    fn time_without_expected_packets_does_not_count() {
        let start = Instant::now();
        let mut dog = Watchdog::new(start);
        let (verdict, now) = run(&mut dog, start, Duration::from_secs(60), false, false);
        assert_eq!(verdict, None);
        assert_eq!(dog.health(), BufferHealth::Starting);
        // The game comes to the front and still no frame: the restart 5 s later.
        let (verdict, _) = run(&mut dog, now, Duration::from_secs(10), false, true);
        let (at, _) = verdict.expect("a restart");
        assert_eq!(at - now, STALL_AFTER);
    }

    /// After 60 s of packets following a restart, a new stall gets a restart again, not
    /// the error.
    #[test]
    fn a_steady_minute_after_a_restart_allows_a_new_restart() {
        let start = Instant::now();
        let mut dog = Watchdog::new(start);
        dog.restarted(start, "no video packet for 5 s".into());
        let (verdict, now) = run(&mut dog, start, STEADY_AFTER + STEP, true, true);
        assert_eq!(verdict, None);
        assert_eq!(dog.health(), BufferHealth::Ok);
        let (verdict, _) = run(&mut dog, now, Duration::from_secs(10), false, true);
        assert!(matches!(verdict, Some((_, Verdict::Restart(_)))));
    }
}
