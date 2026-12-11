//! The watch of the microphone stream (WP-A9).
//!
//! A microphone endpoint can stop while the buffer runs: mixer software restarts its virtual
//! devices, the user unplugs a headset, or the endpoint is invalidated
//! (`AUDCLNT_E_DEVICE_INVALIDATED`). Some of these give a read error, others only stop the
//! packets. Without a watch, the `Mic` track then holds zeros for the rest of the session.
//!
//! [`MicSlot`] drains the stream, and opens it again after a read error or after
//! [`MIC_STALL`] without a packet. For each outage it logs the first stop, the first reopen
//! and the first packet after it, so a dead device that stays listed adds no line at each
//! retry. A stream that gives only silent packets (`AUDCLNT_BUFFERFLAGS_SILENT`) for
//! [`MIC_SILENT_LOG`] is logged once and kept: a muted microphone is valid.

use std::time::{Duration, Instant};

use crate::capture::{DrainBuffers, DrainStats, SourceStream};
use crate::mixer::{MultiStreamMixer, StreamId};

/// No packet for this long while the buffer runs: the microphone stream has stopped.
pub(crate) const MIC_STALL: Duration = Duration::from_secs(2);
/// Only silent packets for this long: log it once (no reopen).
pub(crate) const MIC_SILENT_LOG: Duration = Duration::from_secs(10);
/// The time between two reopen attempts while the microphone stays down.
pub(crate) const MIC_RETRY: Duration = Duration::from_secs(2);

/// Why the microphone stream was dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MicStop {
    /// The stream returned a read error.
    ReadError,
    /// The stream gave no packet for [`MIC_STALL`].
    NoPackets,
}

/// The microphone stream, its mixer input, and its health.
pub(crate) struct MicSlot<S> {
    stream: Option<S>,
    id: StreamId,
    last_packet: Instant,
    silent_since: Option<Instant>,
    silent_logged: bool,
    /// The next reopen attempt while `stream` is `None`.
    retry_at: Instant,
    /// A failed reopen was logged; the next failures are not.
    retry_logged: bool,
    /// True from the first stop until the stream gives a packet again. The lines of a stop
    /// and of a reopen are logged once for each such outage: a device that stays listed but
    /// gives no packet is reopened every [`MIC_RETRY`] with no new log line.
    outage: bool,
    /// The reopens of the current outage.
    outage_reopens: u32,
    stops: u32,
    reopens: u32,
}

impl<S: SourceStream> MicSlot<S> {
    /// A slot for the open `stream`, which feeds the mixer input `id`.
    pub(crate) fn new(stream: S, id: StreamId, now: Instant) -> MicSlot<S> {
        MicSlot {
            stream: Some(stream),
            id,
            last_packet: now,
            silent_since: None,
            silent_logged: false,
            retry_at: now,
            retry_logged: false,
            outage: false,
            outage_reopens: 0,
            stops: 0,
            reopens: 0,
        }
    }

    /// The open stream, if any.
    pub(crate) fn stream(&self) -> Option<&S> {
        self.stream.as_ref()
    }

    /// The number of stops (read errors and stalls) so far.
    #[cfg(test)]
    pub(crate) fn stops(&self) -> u32 {
        self.stops
    }

    /// The number of successful reopens so far.
    #[cfg(test)]
    pub(crate) fn reopens(&self) -> u32 {
        self.reopens
    }

    /// Drains the stream into `mixer`, then checks its health at `now`. A stopped stream is
    /// dropped and opened again with `open` (at once, then every [`MIC_RETRY`]).
    pub(crate) fn service(
        &mut self,
        now: Instant,
        bufs: &mut DrainBuffers,
        mixer: &mut MultiStreamMixer,
        open: &mut dyn FnMut() -> Result<S, String>,
    ) {
        if let Some(stream) = &self.stream {
            match stream.drain(self.id, "microphone", bufs, mixer) {
                Some(stats) => {
                    self.observe(now, stats);
                    if now.duration_since(self.last_packet) >= MIC_STALL {
                        self.drop_stream(now, MicStop::NoPackets);
                    }
                }
                None => self.drop_stream(now, MicStop::ReadError),
            }
        }
        if self.stream.is_none() && now >= self.retry_at {
            self.reopen(now, open);
        }
    }

    /// Notes the packets of one drain.
    fn observe(&mut self, now: Instant, stats: DrainStats) {
        if stats.packets == 0 {
            return;
        }
        self.last_packet = now;
        if self.outage {
            self.outage = false;
            tracing::info!(
                reopens = self.outage_reopens,
                "the microphone gives packets again"
            );
        }
        if stats.silent < stats.packets {
            if self.silent_logged {
                tracing::info!("the microphone gives sound again");
            }
            self.silent_since = None;
            self.silent_logged = false;
            return;
        }
        let since = *self.silent_since.get_or_insert(now);
        if !self.silent_logged && now.duration_since(since) >= MIC_SILENT_LOG {
            self.silent_logged = true;
            tracing::warn!(
                seconds = MIC_SILENT_LOG.as_secs(),
                "the microphone gives only silent packets (muted?); keeping the stream"
            );
        }
    }

    fn drop_stream(&mut self, now: Instant, why: MicStop) {
        if let Some(stream) = self.stream.take() {
            stream.stop();
        }
        self.stops += 1;
        if !self.outage {
            match why {
                MicStop::ReadError => {
                    tracing::warn!("the microphone stream had a read error; opening it again");
                }
                MicStop::NoPackets => tracing::warn!(
                    seconds = MIC_STALL.as_secs(),
                    "the microphone stream gives no packets; opening it again"
                ),
            }
            self.outage = true;
            self.outage_reopens = 0;
            self.retry_logged = false;
        }
        self.retry_at = now;
    }

    fn reopen(&mut self, now: Instant, open: &mut dyn FnMut() -> Result<S, String>) {
        match open() {
            Ok(stream) => {
                self.stream = Some(stream);
                self.last_packet = now;
                self.silent_since = None;
                self.silent_logged = false;
                self.reopens += 1;
                self.outage_reopens += 1;
                if self.outage_reopens == 1 {
                    tracing::info!(reopens = self.reopens, "the microphone is open again");
                }
            }
            Err(err) => {
                if !self.retry_logged {
                    self.retry_logged = true;
                    tracing::warn!(
                        retry_seconds = MIC_RETRY.as_secs(),
                        "the microphone does not open again ({err}); retrying"
                    );
                }
                self.retry_at = now + MIC_RETRY;
            }
        }
    }

    /// Stops the stream. Queued packets can still be drained with [`MicSlot::drain_last`].
    pub(crate) fn stop(&self) {
        if let Some(stream) = &self.stream {
            stream.stop();
        }
    }

    /// Drains the last queued packets (at the stop of the capture).
    pub(crate) fn drain_last(&self, bufs: &mut DrainBuffers, mixer: &mut MultiStreamMixer) {
        if let Some(stream) = &self.stream {
            let _ = stream.drain(self.id, "microphone", bufs, mixer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fn8_types::Ticks;
    use std::cell::Cell;
    use std::rc::Rc;

    /// What a fake microphone does at each drain.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Behavior {
        /// One packet of quiet noise.
        Sound,
        /// One packet flagged silent (zeros).
        Silent,
        /// No packet, no error (the endpoint went away quietly).
        Stalled,
        /// A read error (`AUDCLNT_E_DEVICE_INVALIDATED`).
        Fails,
    }

    struct FakeMic {
        behavior: Rc<Cell<Behavior>>,
        stopped: Rc<Cell<u32>>,
    }

    impl SourceStream for FakeMic {
        fn drain(
            &self,
            id: StreamId,
            _label: &str,
            _bufs: &mut DrainBuffers,
            mixer: &mut MultiStreamMixer,
        ) -> Option<DrainStats> {
            let at = mixer.stream_next_time(id).unwrap_or(Ticks(0));
            match self.behavior.get() {
                Behavior::Sound => {
                    mixer.push_samples(id, at, &[0.001; 960], 2);
                    Some(DrainStats {
                        packets: 1,
                        silent: 0,
                    })
                }
                Behavior::Silent => {
                    mixer.push_samples(id, at, &[0.0; 960], 2);
                    Some(DrainStats {
                        packets: 1,
                        silent: 1,
                    })
                }
                Behavior::Stalled => Some(DrainStats::default()),
                Behavior::Fails => None,
            }
        }
        fn stop(&self) {
            self.stopped.set(self.stopped.get() + 1);
        }
    }

    struct Rig {
        behavior: Rc<Cell<Behavior>>,
        stopped: Rc<Cell<u32>>,
        opens: Rc<Cell<u32>>,
        open_ok: Rc<Cell<bool>>,
        slot: MicSlot<FakeMic>,
        mixer: MultiStreamMixer,
        bufs: DrainBuffers,
        base: Instant,
    }

    impl Rig {
        fn new(behavior: Behavior) -> Rig {
            let behavior = Rc::new(Cell::new(behavior));
            let stopped = Rc::new(Cell::new(0));
            let mut mixer = MultiStreamMixer::with_groups(48_000, 2, Ticks(0), &[1]);
            let id = mixer.add_stream_to_group(0);
            let base = Instant::now();
            let mic = FakeMic {
                behavior: behavior.clone(),
                stopped: stopped.clone(),
            };
            Rig {
                behavior,
                stopped,
                opens: Rc::new(Cell::new(0)),
                open_ok: Rc::new(Cell::new(true)),
                slot: MicSlot::new(mic, id, base),
                mixer,
                bufs: DrainBuffers::new(),
                base,
            }
        }

        /// Services the slot every 10 ms up to `ms` after the start.
        fn run_until(&mut self, from_ms: u64, ms: u64) {
            let (behavior, stopped, opens, open_ok) = (
                self.behavior.clone(),
                self.stopped.clone(),
                self.opens.clone(),
                self.open_ok.clone(),
            );
            let mut open = move || {
                opens.set(opens.get() + 1);
                if open_ok.get() {
                    Ok(FakeMic {
                        behavior: behavior.clone(),
                        stopped: stopped.clone(),
                    })
                } else {
                    Err("device not found".to_owned())
                }
            };
            for t in (from_ms..=ms).step_by(10) {
                let now = self.base + Duration::from_millis(t);
                self.slot
                    .service(now, &mut self.bufs, &mut self.mixer, &mut open);
            }
        }
    }

    #[test]
    fn a_live_microphone_is_never_reopened() {
        let mut rig = Rig::new(Behavior::Sound);
        rig.run_until(0, 60_000);
        assert_eq!((rig.slot.stops(), rig.opens.get()), (0, 0));
    }

    #[test]
    fn a_failing_stream_is_reopened_at_once() {
        let mut rig = Rig::new(Behavior::Sound);
        rig.run_until(0, 1_000);
        rig.behavior.set(Behavior::Fails);
        rig.run_until(1_010, 1_010);
        assert_eq!(rig.slot.stops(), 1);
        assert_eq!(rig.stopped.get(), 1, "the failed stream is stopped");
        assert_eq!(rig.opens.get(), 1);
        assert_eq!(rig.slot.reopens(), 1);
        rig.behavior.set(Behavior::Sound);
        rig.run_until(1_020, 30_000);
        assert_eq!(rig.slot.stops(), 1, "the new stream stays");
        assert!(rig.slot.stream().is_some());
    }

    #[test]
    fn a_stalled_stream_is_reopened_after_two_seconds() {
        let mut rig = Rig::new(Behavior::Sound);
        rig.run_until(0, 1_000);
        rig.behavior.set(Behavior::Stalled);
        rig.run_until(1_010, 2_990);
        assert_eq!(rig.slot.stops(), 0, "under 2 s without packets: no reopen");
        rig.run_until(3_000, 3_000);
        assert_eq!(rig.slot.stops(), 1, "2 s without packets: reopen");
        assert_eq!(rig.opens.get(), 1);
        rig.behavior.set(Behavior::Sound);
        rig.run_until(3_010, 20_000);
        assert_eq!(rig.slot.stops(), 1);
    }

    #[test]
    fn a_missing_device_is_retried_every_two_seconds_until_it_returns() {
        let mut rig = Rig::new(Behavior::Fails);
        rig.open_ok.set(false);
        rig.run_until(0, 9_000);
        assert_eq!(rig.slot.stops(), 1);
        assert!(rig.slot.stream().is_none());
        // Attempts at 0, 2, 4, 6 and 8 s.
        assert_eq!(rig.opens.get(), 5);
        rig.open_ok.set(true);
        rig.behavior.set(Behavior::Sound);
        rig.run_until(9_010, 12_000);
        assert_eq!(rig.slot.reopens(), 1);
        assert!(rig.slot.stream().is_some());
    }

    #[test]
    fn a_muted_microphone_is_kept() {
        let mut rig = Rig::new(Behavior::Silent);
        rig.run_until(0, 60_000);
        assert_eq!((rig.slot.stops(), rig.opens.get()), (0, 0));
        assert!(rig.slot.silent_logged, "10 s of silent packets is noted");
    }

    #[test]
    fn silent_packets_under_ten_seconds_are_not_noted() {
        let mut rig = Rig::new(Behavior::Silent);
        rig.run_until(0, 9_990);
        assert!(!rig.slot.silent_logged);
        rig.behavior.set(Behavior::Sound);
        rig.run_until(10_000, 10_000);
        rig.behavior.set(Behavior::Silent);
        rig.run_until(10_010, 19_990);
        assert!(!rig.slot.silent_logged, "sound resets the silent time");
    }
}
