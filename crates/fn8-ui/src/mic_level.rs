//! The mic meter of the row `Mic level` of Settings > Audio (WP-U15, `design/v2/spec.md`
//! section 25, way 2: the app reads the microphone while the page is open).
//!
//! The page sends the command `watch_mic(on: true)` when Settings > Audio shows and the window
//! is visible, again every 5 s while it stays, and `watch_mic(on: false)` when the page leaves
//! or the window hides. [`MicWatch`] then runs 1 [`fn8_audio::MicMeter`] on the microphone of
//! the config: `audio.microphone_device`, or the default device, as the recorder chooses it.
//! With `audio.microphone` off, no stream opens. A new `Mic device` opens the stream again on
//! the new device. With `audio.noise_suppression` on, the meter runs the noise filter of the
//! recorder, so the bar shows what a clip gets (WP-MD4); a change of it opens the stream again.
//! The meter sends [`UiEvent::MicLevel`] for each window of 100 ms.
//!
//! The lease: each ask keeps the stream for [`MIC_LEASE`]. The stream closes [`MIC_LEASE`]
//! after the last ask, and at once on `on: false`, on a hide or a minimize of the window, and at
//! the exit of the app.

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use fn8_types::config::AudioConfig;

use crate::types::{MicHealth, UiEvent};

/// The stream closes this long after the last ask of the page (the page asks every 5 s).
pub const MIC_LEASE: Duration = Duration::from_secs(15);

/// The meter stream that a `watch_mic` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicWanted {
    /// The device (`None`: the default device).
    pub device: Option<String>,
    /// The bar shows the level after the noise filter (`audio.noise_suppression`).
    pub noise_filter: bool,
}

/// The meter stream that a `watch_mic` asks for: `None` when no stream may run (the ask is
/// `on: false`, the window is hidden or minimized, or `Microphone` is off).
pub fn wanted_microphone(on: bool, shown: bool, audio: &AudioConfig) -> Option<MicWanted> {
    (on && shown && audio.microphone).then(|| MicWanted {
        device: audio.microphone_device.clone(),
        noise_filter: audio.noise_suppression,
    })
}

/// The time up to which the stream may run.
#[derive(Debug, Default)]
pub struct MicLease {
    until: Mutex<Option<Instant>>,
}

impl MicLease {
    /// Keeps the stream for [`MIC_LEASE`] after `now`.
    pub fn renew(&self, now: Instant) {
        *self.lock() = Some(now + MIC_LEASE);
    }

    /// Ends the lease at once.
    pub fn end(&self) {
        *self.lock() = None;
    }

    /// True while the stream may run at `now`.
    pub fn is_live(&self, now: Instant) -> bool {
        self.lock().is_some_and(|until| now < until)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.until.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A running meter. A drop closes its stream.
pub trait MeterRun: Send {
    /// True when the meter ended by itself (its lease ran out).
    fn is_finished(&self) -> bool;
}

impl MeterRun for fn8_audio::MicMeter {
    fn is_finished(&self) -> bool {
        fn8_audio::MicMeter::is_finished(self)
    }
}

/// Starts a meter for a [`MicWanted`] under a lease.
pub type StartMeter =
    dyn Fn(MicWanted, Arc<MicLease>) -> Result<Box<dyn MeterRun>, String> + Send + Sync;

/// The running meter and what it was started for.
struct Running {
    wanted: MicWanted,
    run: Box<dyn MeterRun>,
}

/// The mic meter of the app: at most 1 stream, while the page asks for it. Part of
/// [`crate::AppState`].
pub struct MicWatch {
    lease: Arc<MicLease>,
    running: Mutex<Option<Running>>,
    start: Box<StartMeter>,
}

impl MicWatch {
    /// A watch that starts its meters with `start`.
    pub fn new(start: Box<StartMeter>) -> MicWatch {
        MicWatch {
            lease: Arc::new(MicLease::default()),
            running: Mutex::new(None),
            start,
        }
    }

    /// The watch of the app: [`fn8_audio::MicMeter`] on the real microphone, and each reading
    /// goes to `emit` as [`UiEvent::MicLevel`] while the lease is live.
    pub fn real(emit: impl Fn(UiEvent) + Send + Sync + 'static) -> MicWatch {
        let emit = Arc::new(emit);
        MicWatch::new(Box::new(move |wanted, lease| {
            let emit = Arc::clone(&emit);
            let meter =
                fn8_audio::MicMeter::start(wanted.device, wanted.noise_filter, move |reading| {
                    if !lease.is_live(Instant::now()) {
                        return ControlFlow::Break(());
                    }
                    emit(UiEvent::MicLevel {
                        health: health(reading.health),
                        peak_db: reading.peak_db,
                    });
                    ControlFlow::Continue(())
                })
                .map_err(|err| err.to_string())?;
            Ok(Box::new(meter) as Box<dyn MeterRun>)
        }))
    }

    /// An ask of the page at `now`. `microphone`: the result of [`wanted_microphone`]. Keeps
    /// the running meter when it runs for the same [`MicWanted`]; else closes it and starts
    /// one for the new one. `None` closes the meter.
    pub fn ask(&self, microphone: Option<MicWanted>, now: Instant) {
        let Some(wanted) = microphone else {
            self.stop();
            return;
        };
        self.lease.renew(now);
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running
            .as_ref()
            .is_some_and(|r| r.wanted == wanted && !r.run.is_finished())
        {
            return;
        }
        // The old meter closes its stream before the new one opens.
        *running = None;
        match (self.start)(wanted.clone(), Arc::clone(&self.lease)) {
            Ok(run) => *running = Some(Running { wanted, run }),
            Err(err) => tracing::warn!("cannot start the mic meter: {err}"),
        }
    }

    /// Closes the stream at once (the page left, the window hid, the app exits).
    pub fn stop(&self) {
        self.lease.end();
        let old = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(old);
    }

    /// True while a meter runs.
    pub fn is_running(&self) -> bool {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|r| !r.run.is_finished())
    }
}

/// The JSON value of the state of the meter stream.
fn health(health: fn8_audio::MeterHealth) -> MicHealth {
    match health {
        fn8_audio::MeterHealth::Open => MicHealth::Open,
        fn8_audio::MeterHealth::Muted => MicHealth::Muted,
        fn8_audio::MeterHealth::Reopening => MicHealth::Reopening,
        fn8_audio::MeterHealth::Failed => MicHealth::Failed,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use super::*;

    /// A fake meter: like the sink of [`MicWatch::real`] at its next window, it ends for good
    /// once it sees its lease ended, and it counts its closes.
    struct FakeRun {
        lease: Arc<MicLease>,
        at: Arc<Mutex<Instant>>,
        ended: AtomicBool,
        closed: Arc<AtomicU32>,
    }

    impl MeterRun for FakeRun {
        fn is_finished(&self) -> bool {
            let now = *self.at.lock().unwrap_or_else(PoisonError::into_inner);
            if !self.lease.is_live(now) {
                self.ended.store(true, Ordering::SeqCst);
            }
            self.ended.load(Ordering::SeqCst)
        }
    }

    impl Drop for FakeRun {
        fn drop(&mut self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Bench {
        watch: MicWatch,
        devices: Arc<Mutex<Vec<MicWanted>>>,
        closed: Arc<AtomicU32>,
        at: Arc<Mutex<Instant>>,
        start: Instant,
        fail: Arc<AtomicBool>,
    }

    impl Bench {
        fn new() -> Bench {
            let start = Instant::now();
            let devices = Arc::new(Mutex::new(Vec::new()));
            let closed = Arc::new(AtomicU32::new(0));
            let at = Arc::new(Mutex::new(start));
            let fail = Arc::new(AtomicBool::new(false));
            let (d, c, a, f) = (
                Arc::clone(&devices),
                Arc::clone(&closed),
                Arc::clone(&at),
                Arc::clone(&fail),
            );
            let watch = MicWatch::new(Box::new(move |wanted, lease| {
                if f.load(Ordering::SeqCst) {
                    return Err("no thread".into());
                }
                d.lock().unwrap().push(wanted);
                Ok(Box::new(FakeRun {
                    lease,
                    at: Arc::clone(&a),
                    ended: AtomicBool::new(false),
                    closed: Arc::clone(&c),
                }) as Box<dyn MeterRun>)
            }));
            Bench {
                watch,
                devices,
                closed,
                at,
                start,
                fail,
            }
        }

        /// An ask at `s` seconds after the start, with the noise filter off.
        fn ask(&self, s: u64, microphone: Option<Option<&str>>) {
            self.ask_for(
                s,
                microphone.map(|d| MicWanted {
                    device: d.map(str::to_owned),
                    noise_filter: false,
                }),
            );
        }

        /// An ask at `s` seconds after the start.
        fn ask_for(&self, s: u64, microphone: Option<MicWanted>) {
            let now = self.set(s);
            self.watch.ask(microphone, now);
        }

        fn set(&self, s: u64) -> Instant {
            let now = self.start + Duration::from_secs(s);
            *self.at.lock().unwrap() = now;
            now
        }

        fn opens(&self) -> usize {
            self.devices.lock().unwrap().len()
        }

        fn closes(&self) -> u32 {
            self.closed.load(Ordering::SeqCst)
        }
    }

    fn audio(microphone: bool, device: Option<&str>) -> AudioConfig {
        AudioConfig {
            microphone,
            microphone_device: device.map(str::to_owned),
            ..AudioConfig::default()
        }
    }

    #[test]
    fn no_stream_with_microphone_off_or_a_hidden_window() {
        let on = audio(true, Some("{mic-a}"));
        let wanted = |device: Option<&str>, noise_filter| {
            Some(MicWanted {
                device: device.map(str::to_owned),
                noise_filter,
            })
        };
        assert_eq!(
            wanted_microphone(true, true, &on),
            wanted(Some("{mic-a}"), false)
        );
        assert_eq!(
            wanted_microphone(true, true, &audio(true, None)),
            wanted(None, false),
            "the default device"
        );
        let filtered = AudioConfig {
            noise_suppression: true,
            ..audio(true, None)
        };
        assert_eq!(
            wanted_microphone(true, true, &filtered),
            wanted(None, true),
            "the noise filter of the config"
        );
        assert_eq!(
            wanted_microphone(true, true, &audio(false, Some("{mic-a}"))),
            None
        );
        assert_eq!(
            wanted_microphone(true, false, &on),
            None,
            "hidden or minimized"
        );
        assert_eq!(wanted_microphone(false, true, &on), None);
    }

    #[test]
    fn asks_every_5_s_keep_one_stream() {
        let bench = Bench::new();
        for s in (0..60).step_by(5) {
            bench.ask(s, Some(None));
            assert!(bench.watch.is_running());
        }
        assert_eq!(
            bench.opens(),
            1,
            "each ask renews the lease of the same stream"
        );
        assert_eq!(bench.closes(), 0);
    }

    #[test]
    fn the_stream_closes_15_s_after_the_last_ask() {
        let bench = Bench::new();
        bench.ask(0, Some(None));
        bench.set(14);
        assert!(bench.watch.is_running(), "14 s after the ask");
        bench.set(15);
        assert!(!bench.watch.is_running(), "15 s after the ask");
        // A later ask opens a new stream.
        bench.ask(20, Some(None));
        assert!(bench.watch.is_running());
        assert_eq!(bench.opens(), 2);
        assert_eq!(bench.closes(), 1);
    }

    #[test]
    fn on_false_closes_the_stream_at_once() {
        let bench = Bench::new();
        bench.ask(0, Some(None));
        bench.ask(1, None);
        assert!(!bench.watch.is_running());
        assert_eq!(bench.closes(), 1);
        bench.ask(2, Some(None));
        bench.watch.stop();
        assert!(!bench.watch.is_running());
        assert_eq!(bench.closes(), 2);
    }

    #[test]
    fn a_new_mic_device_reopens_the_stream_on_it() {
        let bench = Bench::new();
        bench.ask(0, Some(Some("{mic-a}")));
        bench.ask(1, Some(Some("{mic-b}")));
        bench.ask(2, Some(Some("{mic-b}")));
        bench.ask(3, Some(None));
        let devices: Vec<Option<String>> = bench
            .devices
            .lock()
            .unwrap()
            .iter()
            .map(|w| w.device.clone())
            .collect();
        assert_eq!(
            devices,
            vec![Some("{mic-a}".into()), Some("{mic-b}".into()), None]
        );
        assert_eq!(
            bench.closes(),
            2,
            "the old stream closes before the new one opens"
        );
        assert!(bench.watch.is_running());
    }

    /// WP-MD4: a change of `Noise filter` opens the stream again with the new filter, so the
    /// bar shows the level that a clip gets.
    #[test]
    fn a_new_noise_filter_reopens_the_stream_with_it() {
        let bench = Bench::new();
        let filtered = |noise_filter| {
            Some(MicWanted {
                device: None,
                noise_filter,
            })
        };
        bench.ask_for(0, filtered(false));
        bench.ask_for(1, filtered(true));
        bench.ask_for(2, filtered(true));
        assert_eq!(
            *bench.devices.lock().unwrap(),
            vec![filtered(false).unwrap(), filtered(true).unwrap()]
        );
        assert_eq!(
            bench.closes(),
            1,
            "the old stream closes before the new one opens"
        );
        assert!(bench.watch.is_running());
    }

    #[test]
    fn a_meter_that_does_not_start_is_tried_at_the_next_ask() {
        let bench = Bench::new();
        bench.fail.store(true, Ordering::SeqCst);
        bench.ask(0, Some(None));
        assert!(!bench.watch.is_running());
        bench.fail.store(false, Ordering::SeqCst);
        bench.ask(5, Some(None));
        assert!(bench.watch.is_running());
    }

    #[test]
    fn the_lease_is_live_only_up_to_its_end() {
        let lease = MicLease::default();
        let now = Instant::now();
        assert!(!lease.is_live(now), "no ask yet");
        lease.renew(now);
        assert!(lease.is_live(now + MIC_LEASE - Duration::from_millis(1)));
        assert!(!lease.is_live(now + MIC_LEASE));
        lease.renew(now);
        lease.end();
        assert!(!lease.is_live(now));
    }
}
