//! The region tap: pictures of 1 to [`MAX_RECTS`] rectangles of one captured frame, from the
//! video thread to another thread (WP-AC9; more rectangles and a change while the tap lives:
//! WP-AC19).

use std::fmt::Display;
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use fn8_capture::{GpuDevice, Rect, RegionPicture, RegionReader, qpc_now};
use fn8_types::Ticks;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

/// The shortest time between two log lines about tap errors.
const LOG_INTERVAL: i64 = 10 * Ticks::PER_SECOND;

/// The most rectangles of one sample.
pub const MAX_RECTS: usize = 4;

const NO_RECT: Rect = Rect {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
};

/// The rectangles of one sample of a [`RegionTap`]: 1 to [`MAX_RECTS`] rectangles, in their
/// order. A sample has one picture of each, of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TapRects {
    len: usize,
    rects: [Rect; MAX_RECTS],
}

impl TapRects {
    /// One rectangle.
    pub fn one(rect: Rect) -> TapRects {
        let mut rects = [NO_RECT; MAX_RECTS];
        rects[0] = rect;
        TapRects { len: 1, rects }
    }

    /// The rectangles of `rects`, or `None` for no rectangle or more than [`MAX_RECTS`].
    pub fn new(rects: &[Rect]) -> Option<TapRects> {
        if rects.is_empty() || rects.len() > MAX_RECTS {
            return None;
        }
        let mut all = [NO_RECT; MAX_RECTS];
        all[..rects.len()].copy_from_slice(rects);
        Some(TapRects {
            len: rects.len(),
            rects: all,
        })
    }

    /// The rectangles in their order.
    pub fn as_slice(&self) -> &[Rect] {
        &self.rects[..self.len]
    }
}

/// The function from the content size of a frame to the rectangles that the tap reads.
type RegionsFn = dyn Fn(u32, u32) -> Option<TapRects> + Send + Sync;

/// What the tap reads: the interval and the rectangles for a content size.
#[derive(Clone)]
struct Plan {
    interval: Ticks,
    regions: Arc<RegionsFn>,
}

/// Counters of a [`RegionTap`], over all pipelines that used it. With more than 1 rectangle in
/// a sample, `copies`, `errors` and the 3 times count each rectangle, and `pictures` counts
/// the samples (each with a picture of each rectangle).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TapStats {
    /// Copies of a rectangle that the video thread queued on the GPU.
    pub copies: u64,
    /// Samples with pictures that the tap gave to the receiver ([`TapSample::Picture`]).
    pub pictures: u64,
    /// [`TapSample::Repeat`] samples.
    pub repeats: u64,
    /// [`TapSample::NoRegion`] samples.
    pub no_regions: u64,
    /// Samples that a newer sample replaced before the receiver took them.
    pub replaced: u64,
    /// Failed copies and reads of a rectangle, and rectangles of the region function that are
    /// not inside the frame. Each one skips a sample.
    pub errors: u64,
    /// The longest time of one copy call of a rectangle on the video thread that reused the
    /// staging texture of its reader (each copy after the first of a rectangle size).
    pub copy_time_max: Duration,
    /// The longest time of one copy call of a rectangle on the video thread that made the
    /// staging texture (the first copy of a rectangle size in a pipeline).
    pub first_copy_time_max: Duration,
    /// The longest time of one read call of a rectangle on the video thread (with or without a
    /// picture).
    pub read_time_max: Duration,
}

#[derive(Default)]
struct TapCounters {
    copies: AtomicU64,
    pictures: AtomicU64,
    repeats: AtomicU64,
    no_regions: AtomicU64,
    replaced: AtomicU64,
    errors: AtomicU64,
    copy_nanos_max: AtomicU64,
    first_copy_nanos_max: AtomicU64,
    read_nanos_max: AtomicU64,
}

impl TapCounters {
    fn snapshot(&self) -> TapStats {
        TapStats {
            copies: self.copies.load(Ordering::Relaxed),
            pictures: self.pictures.load(Ordering::Relaxed),
            repeats: self.repeats.load(Ordering::Relaxed),
            no_regions: self.no_regions.load(Ordering::Relaxed),
            replaced: self.replaced.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            copy_time_max: Duration::from_nanos(self.copy_nanos_max.load(Ordering::Relaxed)),
            first_copy_time_max: Duration::from_nanos(
                self.first_copy_nanos_max.load(Ordering::Relaxed),
            ),
            read_time_max: Duration::from_nanos(self.read_nanos_max.load(Ordering::Relaxed)),
        }
    }
}

fn add(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// A sample that waits for the receiver.
enum Sample {
    /// One picture of each rectangle of the sample.
    Picture(Vec<RegionPicture>),
    Repeat(Ticks),
    NoRegion {
        width: u32,
        height: u32,
        time: Ticks,
    },
}

impl Sample {
    fn into_buffer(self) -> Option<Vec<RegionPicture>> {
        match self {
            Sample::Picture(pictures) => Some(pictures),
            Sample::Repeat(_) | Sample::NoRegion { .. } => None,
        }
    }
}

/// The handover between the video thread and the receiver.
#[derive(Default)]
struct Slot {
    /// The newest sample that the receiver did not take.
    sample: Option<Sample>,
    /// The picture buffers of a sample that the receiver gave back.
    free: Option<Vec<RegionPicture>>,
    /// Set by [`TapReceiver::waker`] to wake a blocked wait immediately without a sample.
    woken: bool,
}

/// The state that the tap, its receiver and the video threads share.
struct TapShared {
    on: AtomicBool,
    /// What the tap reads, and its count of changes: a video thread reads the plan again when
    /// the count changes.
    plan: Mutex<Plan>,
    changes: AtomicU64,
    slot: Mutex<Slot>,
    ready: Condvar,
    counters: TapCounters,
    /// The QPC time of the last log line about an error.
    last_log: AtomicI64,
}

impl TapShared {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn plan(&self) -> Plan {
        self.plan.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Counts an error and writes a log line if the last one is 10 s old or older.
    fn error(&self, error: impl Display) {
        add(&self.counters.errors);
        let now = qpc_now().0;
        let last = self.last_log.load(Ordering::Relaxed);
        if now.saturating_sub(last) >= LOG_INTERVAL
            && self
                .last_log
                .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            tracing::warn!("region tap skipped a sample: {error}");
        }
    }
}

/// The tap of 1 to [`MAX_RECTS`] rectangles of the captured frames: the video thread copies
/// the rectangles of one frame 1 time in each interval and gives their pictures as one sample
/// to the [`TapReceiver`].
///
/// One tap lives longer than a pipeline: give it to each [`crate::VideoPipeline`] that
/// starts (`start_with_tap`, `start_synthetic_with_tap`), one pipeline at a time. The
/// receiver stays the same. A clone is a second handle of the same tap. The rectangles and the
/// interval can change while the tap lives ([`RegionTap::set_rects`]).
#[derive(Clone)]
pub struct RegionTap {
    shared: Arc<TapShared>,
}

impl RegionTap {
    /// Makes a tap of 1 rectangle that is off, and its receiver.
    ///
    /// `interval`: the time from one sample to the next (0.5 s for the kill feed). It must be
    /// more than zero. `region`: the rectangle for a content size (width, height) of the
    /// frames, or `None` for a size that the caller does not read. The video thread calls it
    /// when the content size changes. It must be fast and must not panic.
    pub fn new<F>(interval: Ticks, region: F) -> (RegionTap, TapReceiver)
    where
        F: Fn(u32, u32) -> Option<Rect> + Send + Sync + 'static,
    {
        Self::with_rects(interval, move |w, h| region(w, h).map(TapRects::one))
    }

    /// Makes a tap that is off, and its receiver, with the rectangles of `regions`: 1 to
    /// [`MAX_RECTS`] rectangles of one frame for a content size, or `None` for a size that the
    /// caller does not read. `interval` as in [`RegionTap::new`].
    pub fn with_rects<F>(interval: Ticks, regions: F) -> (RegionTap, TapReceiver)
    where
        F: Fn(u32, u32) -> Option<TapRects> + Send + Sync + 'static,
    {
        assert!(
            interval > Ticks::ZERO,
            "the tap interval must be more than zero"
        );
        let shared = Arc::new(TapShared {
            on: AtomicBool::new(false),
            plan: Mutex::new(Plan {
                interval,
                regions: Arc::new(regions),
            }),
            changes: AtomicU64::new(0),
            slot: Mutex::new(Slot::default()),
            ready: Condvar::new(),
            counters: TapCounters::default(),
            last_log: AtomicI64::new(i64::MIN),
        });
        (
            RegionTap {
                shared: Arc::clone(&shared),
            },
            TapReceiver { shared },
        )
    }

    /// Changes the interval and the rectangles (the game that records changed). The running
    /// pipeline applies the change at its next tick, with no new pipeline: it drops a copy
    /// that it did not read and a sample that it could not hand over yet, reads the rectangles
    /// for the content size of the frames again, and the next sample is due at once. No
    /// `Repeat` comes before the first picture of the new rectangles. `interval` must be more
    /// than zero.
    pub fn set_rects<F>(&self, interval: Ticks, regions: F)
    where
        F: Fn(u32, u32) -> Option<TapRects> + Send + Sync + 'static,
    {
        assert!(
            interval > Ticks::ZERO,
            "the tap interval must be more than zero"
        );
        *self.shared.plan.lock().unwrap_or_else(|p| p.into_inner()) = Plan {
            interval,
            regions: Arc::new(regions),
        };
        self.shared.changes.fetch_add(1, Ordering::Release);
    }

    /// Turns the tap on or off. The running pipeline applies it at its next tick: no new
    /// pipeline. Off: the video thread does 1 atomic load for each tick and no GPU call
    /// for the tap, and it drops a sample that it could not hand over yet.
    pub fn set_on(&self, on: bool) {
        self.shared.on.store(on, Ordering::Relaxed);
    }

    /// True while the tap is on.
    pub fn is_on(&self) -> bool {
        self.shared.on.load(Ordering::Relaxed)
    }

    /// The counters so far.
    pub fn stats(&self) -> TapStats {
        self.shared.counters.snapshot()
    }
}

/// The receiver of the samples of a [`RegionTap`]. It keeps only the newest sample: a sample
/// that the receiver did not take is replaced by the next one (counted in
/// [`TapStats::replaced`]).
pub struct TapReceiver {
    shared: Arc<TapShared>,
}

impl TapReceiver {
    /// Returns a wake handle that interrupts a blocked [`Self::recv_timeout`] or
    /// [`Self::recv_wait`] call immediately, with no lost wakeup if called just before waiting.
    pub fn waker(&self) -> Arc<dyn Fn() + Send + Sync> {
        let shared = Arc::clone(&self.shared);
        Arc::new(move || {
            let mut slot = shared.slot();
            slot.woken = true;
            drop(slot);
            shared.ready.notify_all();
        })
    }

    /// The next sample, or `None` when [`Self::waker`] wakes the wait or `timeout` elapses
    /// (`None` timeout sleeps until a sample or a wake arrives).
    pub fn recv_wait(&self, timeout: Option<Duration>) -> Option<TapSample> {
        let deadline = timeout.map(|d| Instant::now() + d);
        let mut slot = self.shared.slot();
        loop {
            if let Some(sample) = slot.sample.take() {
                return Some(self.wrap(sample));
            }
            if std::mem::take(&mut slot.woken) {
                return None;
            }
            match deadline {
                Some(until) => {
                    let now = Instant::now();
                    if now >= until {
                        return None;
                    }
                    slot = self
                        .shared
                        .ready
                        .wait_timeout(slot, until - now)
                        .unwrap_or_else(|p| p.into_inner())
                        .0;
                }
                None => {
                    slot = self
                        .shared
                        .ready
                        .wait(slot)
                        .unwrap_or_else(|p| p.into_inner());
                }
            }
        }
    }

    /// The next sample, or `None` when none comes in `timeout` (or a wake arrives).
    pub fn recv_timeout(&self, timeout: Duration) -> Option<TapSample> {
        self.recv_wait(Some(timeout))
    }

    /// The sample that waits now, if one waits.
    pub fn try_recv(&self) -> Option<TapSample> {
        let sample = self.shared.slot().sample.take()?;
        Some(self.wrap(sample))
    }

    fn wrap(&self, sample: Sample) -> TapSample {
        match sample {
            Sample::Picture(pictures) => TapSample::Picture(TapPicture {
                pictures,
                shared: Arc::clone(&self.shared),
            }),
            Sample::Repeat(time) => TapSample::Repeat { time },
            Sample::NoRegion {
                width,
                height,
                time,
            } => TapSample::NoRegion {
                width,
                height,
                time,
            },
        }
    }
}

/// One sample of a [`RegionTap`].
#[derive(Debug)]
pub enum TapSample {
    /// New pictures of the rectangles, one of each, of one frame.
    Picture(TapPicture),
    /// A sample was due, and no new frame came since the last picture: the picture is the
    /// same as the last [`TapSample::Picture`], at `time`. The tap also sends it when frames
    /// came after the last picture but no new frame came in the whole interval after the due
    /// time (a still screen right after a change: the tap cannot read a frame that went back
    /// to the capture pool). No `Repeat` comes before the first picture after the tap turned
    /// on, a new pipeline started, or the rectangles changed.
    Repeat {
        /// The time of the tick, on the clock of the packets.
        time: Ticks,
    },
    /// The region function gave no rectangles (or a rectangle that is not inside the frame)
    /// for the content size `width` x `height`: the tap makes no copy. It comes 1 time for
    /// each change of the content size, and again after the tap turned on, a new pipeline
    /// started, or the region function changed.
    NoRegion {
        /// The content width of the frames.
        width: u32,
        /// The content height of the frames.
        height: u32,
        /// The time of the tick, on the clock of the packets.
        time: Ticks,
    },
}

/// The pictures of the rectangles of one sample, one for each rectangle in the order of
/// [`TapRects`], of one frame. Each is a [`RegionPicture`]: `bgra`, `width`, `height`, `stride`
/// (row `y` starts at byte `y * stride`) and `time`. `time` is the time of the tick whose
/// packet shows the frame (`Packet::time` of the ring), the same for each picture. It
/// dereferences to the picture of the first rectangle (the only one of a tap of 1
/// rectangle). The buffers go back to the tap when the `TapPicture` drops.
pub struct TapPicture {
    pictures: Vec<RegionPicture>,
    shared: Arc<TapShared>,
}

impl TapPicture {
    /// The picture of each rectangle, in the order of the rectangles.
    pub fn pictures(&self) -> &[RegionPicture] {
        &self.pictures
    }
}

impl Deref for TapPicture {
    type Target = RegionPicture;

    fn deref(&self) -> &RegionPicture {
        &self.pictures[0]
    }
}

impl Drop for TapPicture {
    fn drop(&mut self) {
        let buffers = std::mem::take(&mut self.pictures);
        let mut slot = self.shared.slot();
        if slot.free.is_none() {
            slot.free = Some(buffers);
        }
    }
}

impl std::fmt::Debug for TapPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sizes: Vec<(u32, u32)> = self.pictures.iter().map(|p| (p.width, p.height)).collect();
        f.debug_struct("TapPicture")
            .field("sizes", &sizes)
            .field("time", &self.pictures[0].time)
            .finish_non_exhaustive()
    }
}

/// What the tap does on one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    Copy,
    Repeat,
}

/// When the tap takes a sample: a pure state machine of the tick times.
#[derive(Clone, Debug)]
struct Schedule {
    interval: Ticks,
    /// The time from which the next sample is due. `None` before the first tick.
    due: Option<Ticks>,
    /// A picture of the current rectangle was copied: a `Repeat` may follow it.
    pictured: bool,
    /// A new frame came since the last sample.
    changed: bool,
}

impl Schedule {
    fn new(interval: Ticks) -> Schedule {
        Schedule {
            interval,
            due: None,
            pictured: false,
            changed: false,
        }
    }

    /// Forgets everything: the first tick after this is due at once, and no `Repeat` comes
    /// before the next copy.
    fn reset(&mut self) {
        *self = Schedule::new(self.interval);
    }

    /// The receiver has no valid last picture (a new rectangle, a failed copy or read): no
    /// `Repeat` comes before the next copy.
    fn forget_picture(&mut self) {
        self.pictured = false;
        self.changed = true;
    }

    /// One tick at `time`. `new_frame`: the tick has a new frame.
    fn tick(&mut self, time: Ticks, new_frame: bool) -> Step {
        self.changed |= new_frame;
        let due = *self.due.get_or_insert(time);
        if time < due {
            return Step::Nothing;
        }
        if new_frame {
            self.due = Some(time + self.interval);
            self.changed = false;
            self.pictured = true;
            return Step::Copy;
        }
        if self.pictured && (!self.changed || time >= due + self.interval) {
            self.due = Some(time + self.interval);
            self.changed = false;
            return Step::Repeat;
        }
        Step::Nothing
    }
}

/// The video-thread side of the handover. It never blocks: when the receiver holds the
/// lock, the sample waits in `outbox` for the next tick.
struct Sender {
    shared: Arc<TapShared>,
    outbox: Option<Sample>,
    /// The buffers that the next reads fill, one for each rectangle.
    spare: Vec<RegionPicture>,
}

impl Sender {
    fn new(shared: Arc<TapShared>) -> Sender {
        Sender {
            shared,
            outbox: None,
            spare: Vec::new(),
        }
    }

    /// Sends the pictures in `spare`.
    fn send_picture(&mut self) {
        let pictures = std::mem::take(&mut self.spare);
        self.send(Sample::Picture(pictures));
    }

    fn send(&mut self, sample: Sample) {
        if let Some(old) = self.outbox.replace(sample) {
            add(&self.shared.counters.replaced);
            Self::reuse(&mut self.spare, old.into_buffer());
        }
        self.flush();
    }

    /// Takes `buffers` as the buffers of `spare` if `spare` has none. Returns the buffers
    /// when `spare` keeps its own.
    fn reuse(
        spare: &mut Vec<RegionPicture>,
        buffers: Option<Vec<RegionPicture>>,
    ) -> Option<Vec<RegionPicture>> {
        match buffers {
            Some(buffers) if spare.capacity() == 0 => {
                *spare = buffers;
                None
            }
            other => other,
        }
    }

    /// Hands the waiting sample to the receiver if the lock is free.
    fn flush(&mut self) {
        let Some(sample) = self.outbox.take() else {
            return;
        };
        let mut slot = match self.shared.slot.try_lock() {
            Ok(slot) => slot,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => {
                self.outbox = Some(sample);
                return;
            }
        };
        let mut back = None;
        if let Some(old) = slot.sample.replace(sample) {
            add(&self.shared.counters.replaced);
            back = old.into_buffer();
        }
        if back.is_none() && self.spare.capacity() == 0 {
            back = slot.free.take();
        }
        if let Some(buffers) = Self::reuse(&mut self.spare, back)
            && slot.free.is_none()
        {
            slot.free = Some(buffers);
        }
        drop(slot);
        self.shared.ready.notify_one();
    }

    /// Drops the waiting sample and keeps its buffers.
    fn clear(&mut self) {
        if let Some(sample) = self.outbox.take() {
            Self::reuse(&mut self.spare, sample.into_buffer());
        }
    }
}

/// The tap in one video thread: the plan, the schedule, one reader for each rectangle, and the
/// sender.
pub(crate) struct TapRunner {
    shared: Arc<TapShared>,
    device: GpuDevice,
    /// The plan of the tap, and the count of changes of the plan that it saw.
    plan: Plan,
    changes: u64,
    /// One reader for each rectangle (made at the first copy of its rectangle).
    readers: Vec<RegionReader>,
    schedule: Schedule,
    sender: Sender,
    /// The tap was on at the last tick.
    active: bool,
    /// The content size of the last new frame while the tap was on.
    size: Option<(u32, u32)>,
    /// The rectangles for `size`.
    rects: Option<TapRects>,
    /// The copies of a sample wait for their reads.
    reading: bool,
    /// The count of the rectangles of the copies that wait.
    copied: usize,
    /// The rectangles whose copy the reader read.
    read: [bool; MAX_RECTS],
    /// The size of the staging texture of each reader: the size of its last good copy.
    staged: [Option<(u32, u32)>; MAX_RECTS],
}

impl TapRunner {
    /// The tap for a video thread on `device`. Makes no GPU call.
    pub(crate) fn new(device: &GpuDevice, tap: &RegionTap) -> TapRunner {
        let shared = Arc::clone(&tap.shared);
        let changes = shared.changes.load(Ordering::Acquire);
        let plan = shared.plan();
        TapRunner {
            schedule: Schedule::new(plan.interval),
            sender: Sender::new(Arc::clone(&shared)),
            device: device.clone(),
            readers: Vec::new(),
            plan,
            changes,
            shared,
            active: false,
            size: None,
            rects: None,
            reading: false,
            copied: 0,
            read: [false; MAX_RECTS],
            staged: [None; MAX_RECTS],
        }
    }

    /// One output tick at `time` (the packet time of the tick). `frame`: the new frame of the
    /// tick (its texture and content size), `None` when the tick repeats the last frame.
    /// Call it before the frame goes back to the capture pool.
    pub(crate) fn tick(&mut self, time: Ticks, frame: Option<(&ID3D11Texture2D, (u32, u32))>) {
        if !self.shared.on.load(Ordering::Relaxed) {
            if self.active {
                self.stop();
            }
            return;
        }
        self.active = true;
        let changes = self.shared.changes.load(Ordering::Acquire);
        if changes != self.changes {
            self.replan(changes, time);
        }
        self.sender.flush();
        if self.reading {
            self.read();
        }
        if let Some((_, size)) = frame
            && self.size != Some(size)
        {
            self.resize(size, time);
        }
        let Some(rects) = self.rects else {
            return;
        };
        match self.schedule.tick(time, frame.is_some()) {
            Step::Copy => {
                if let Some((texture, _)) = frame {
                    self.copy(texture, &rects, time);
                }
            }
            // A picture that was not read yet must come first.
            Step::Repeat if !self.reading => {
                add(&self.shared.counters.repeats);
                self.sender.send(Sample::Repeat(time));
            }
            Step::Repeat | Step::Nothing => {}
        }
    }

    /// The tap turned off: forget the state, so the next on starts fresh.
    fn stop(&mut self) {
        self.active = false;
        self.schedule.reset();
        self.sender.clear();
        self.size = None;
        self.rects = None;
        self.reading = false;
    }

    /// The plan changed: the new interval and rectangles apply from this tick. The copies that
    /// wait and a sample that was not handed over are dropped, the next sample is due at once,
    /// and the rectangles for the content size of the frames are read again.
    fn replan(&mut self, changes: u64, time: Ticks) {
        self.changes = changes;
        self.plan = self.shared.plan();
        self.schedule = Schedule::new(self.plan.interval);
        self.reading = false;
        self.sender.clear();
        self.rects = None;
        if let Some(size) = self.size {
            self.resize(size, time);
        }
    }

    /// The video thread stops: read the copy that waits, so each copy gives its picture (the
    /// pacer timer ends a wait at once on a stop, before the tick that would read it).
    pub(crate) fn finish(&mut self) {
        if self.active && self.reading {
            self.read();
            self.sender.flush();
        }
    }

    fn resize(&mut self, size: (u32, u32), time: Ticks) {
        self.size = Some(size);
        let (width, height) = size;
        let inside = |r: &Rect| {
            r.left < r.right && r.top < r.bottom && r.right <= width && r.bottom <= height
        };
        let rects = match (self.plan.regions)(width, height) {
            Some(rects) if rects.as_slice().iter().all(inside) => Some(rects),
            Some(rects) => {
                self.shared.error(format_args!(
                    "the regions {:?} are not inside the frame of {width}x{height}",
                    rects.as_slice()
                ));
                None
            }
            None => None,
        };
        if rects != self.rects {
            self.schedule.forget_picture();
            self.rects = rects;
        }
        if rects.is_none() {
            self.reading = false;
            add(&self.shared.counters.no_regions);
            self.sender.send(Sample::NoRegion {
                width,
                height,
                time,
            });
        }
    }

    /// Queues the copy of each rectangle of the frame. A failed copy skips the sample.
    fn copy(&mut self, texture: &ID3D11Texture2D, rects: &TapRects, time: Ticks) {
        let rects = rects.as_slice();
        while self.readers.len() < rects.len() {
            self.readers.push(RegionReader::new(&self.device));
        }
        self.reading = false;
        for (i, &rect) in rects.iter().enumerate() {
            let size = (rect.width(), rect.height());
            let started = Instant::now();
            let result = self.readers[i].copy(texture, rect, time);
            let counters = &self.shared.counters;
            if self.staged[i] == Some(size) {
                max_nanos(&counters.copy_nanos_max, started);
            } else {
                max_nanos(&counters.first_copy_nanos_max, started);
            }
            match result {
                Ok(()) => {
                    add(&counters.copies);
                    self.staged[i] = Some(size);
                }
                Err(error) => {
                    self.schedule.forget_picture();
                    self.shared.error(error);
                    return;
                }
            }
        }
        self.reading = true;
        self.copied = rects.len();
        self.read = [false; MAX_RECTS];
    }

    /// Reads each copy that waits. When each rectangle has its picture, the sample goes to
    /// the receiver. A failed read skips the sample.
    fn read(&mut self) {
        let n = self.copied;
        if self.sender.spare.len() != n {
            self.sender.spare.resize_with(n, RegionPicture::default);
        }
        for i in 0..n {
            if self.read[i] {
                continue;
            }
            let started = Instant::now();
            let result = self.readers[i].read(&mut self.sender.spare[i]);
            max_nanos(&self.shared.counters.read_nanos_max, started);
            match result {
                Ok(true) => self.read[i] = true,
                Ok(false) => {}
                Err(error) => {
                    self.reading = false;
                    self.schedule.forget_picture();
                    self.shared.error(error);
                    return;
                }
            }
        }
        if self.read[..n].iter().all(|&done| done) {
            self.reading = false;
            add(&self.shared.counters.pictures);
            self.sender.send_picture();
        }
    }
}

fn max_nanos(counter: &AtomicU64, started: Instant) {
    counter.fetch_max(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: i64 = 60;
    const HALF_SECOND: Ticks = Ticks(Ticks::PER_SECOND / 2);

    fn tick_time(index: i64) -> Ticks {
        Ticks(index * Ticks::PER_SECOND / FPS)
    }

    /// Runs ticks `from..to` at 60 each second; `new_frame(index)` says which have a new
    /// frame. Returns the steps that are not `Nothing`, with their tick index.
    fn run(
        schedule: &mut Schedule,
        ticks: std::ops::Range<i64>,
        new_frame: impl Fn(i64) -> bool,
    ) -> Vec<(i64, Step)> {
        ticks
            .filter_map(|i| {
                let new = new_frame(i);
                let step = schedule.tick(tick_time(i), new);
                if step == Step::Copy {
                    assert!(new, "a copy on tick {i} without a new frame");
                }
                (step != Step::Nothing).then_some((i, step))
            })
            .collect()
    }

    /// Item 1 of the tests: with a new frame on each tick, 1 copy in each 0.5 s.
    #[test]
    fn copies_once_each_interval() {
        let mut schedule = Schedule::new(HALF_SECOND);
        let steps = run(&mut schedule, 0..600, |_| true);
        assert_eq!(steps.len(), 20, "10 s give 20 copies: {steps:?}");
        for (k, (index, step)) in steps.iter().enumerate() {
            assert_eq!(*step, Step::Copy);
            assert_eq!(*index, k as i64 * 30, "copy {k} 0.5 s after the last one");
        }
    }

    /// Copies come only on ticks with a new frame, never closer than the interval.
    #[test]
    fn copies_only_on_new_frames() {
        let mut schedule = Schedule::new(HALF_SECOND);
        // A source of 7 frames each second: a new frame on each ninth tick or so.
        let steps = run(&mut schedule, 0..600, |i| i % 9 == 4);
        let copies: Vec<i64> = steps
            .iter()
            .filter(|(_, s)| *s == Step::Copy)
            .map(|(i, _)| *i)
            .collect();
        assert!(steps.iter().all(|(_, s)| *s == Step::Copy), "{steps:?}");
        assert!(copies.iter().all(|i| i % 9 == 4));
        for pair in copies.windows(2) {
            assert!(pair[1] - pair[0] >= 30, "copies {pair:?} closer than 0.5 s");
            assert!(pair[1] - pair[0] < 30 + 9, "copies {pair:?} wait too long");
        }
        assert_eq!(copies.len(), 17, "{copies:?}");
    }

    /// With no new frame for 3 s, a repeat comes 2 times each second.
    #[test]
    fn still_picture_repeats_twice_each_second() {
        let mut schedule = Schedule::new(HALF_SECOND);
        assert_eq!(run(&mut schedule, 0..1, |_| true), [(0, Step::Copy)]);
        let steps = run(&mut schedule, 1..181, |_| false);
        assert_eq!(
            steps,
            (1..=6).map(|k| (k * 30, Step::Repeat)).collect::<Vec<_>>()
        );
        // A new frame ends the repeats: the next due tick copies it.
        let steps = run(&mut schedule, 181..240, |_| true);
        assert_eq!(steps, [(210, Step::Copy)]);
    }

    /// A frame after the last copy and then a still screen: the sample waits 1 interval for
    /// a new frame, then a repeat comes, then repeats 2 times each second.
    #[test]
    fn change_then_still_repeats_after_one_interval() {
        let mut schedule = Schedule::new(HALF_SECOND);
        let steps = run(&mut schedule, 0..300, |i| i == 0 || i == 10);
        assert_eq!(
            steps,
            [
                (0, Step::Copy),
                (60, Step::Repeat),
                (90, Step::Repeat),
                (120, Step::Repeat),
                (150, Step::Repeat),
                (180, Step::Repeat),
                (210, Step::Repeat),
                (240, Step::Repeat),
                (270, Step::Repeat),
            ]
        );
    }

    /// No repeat before the first copy: a still screen after the start gives nothing.
    #[test]
    fn no_repeat_before_the_first_picture() {
        let mut schedule = Schedule::new(HALF_SECOND);
        assert!(run(&mut schedule, 0..180, |_| false).is_empty());
        assert_eq!(run(&mut schedule, 180..181, |_| true), [(180, Step::Copy)]);
        schedule.forget_picture();
        assert!(run(&mut schedule, 181..300, |_| false).is_empty());
    }

    /// Off gives nothing; on again starts with a copy at the first new frame.
    #[test]
    fn reset_starts_fresh() {
        let mut schedule = Schedule::new(HALF_SECOND);
        assert_eq!(run(&mut schedule, 0..20, |_| true), [(0, Step::Copy)]);
        schedule.reset();
        assert_eq!(run(&mut schedule, 20..21, |_| true), [(20, Step::Copy)]);
    }

    fn tap() -> (RegionTap, TapReceiver) {
        RegionTap::new(HALF_SECOND, |_, _| None)
    }

    /// Fills `count` spare buffers as `RegionReader::read` does, with `value + i` in each byte
    /// of picture `i`.
    fn fill_pictures(sender: &mut Sender, count: usize, value: u8, time: i64) {
        sender.spare.resize_with(count, RegionPicture::default);
        for (i, picture) in sender.spare.iter_mut().enumerate() {
            picture.bgra.clear();
            picture.bgra.extend_from_slice(&[value + i as u8; 64]);
            picture.width = 4;
            picture.height = 4;
            picture.stride = 16;
            picture.time = Ticks(time);
        }
    }

    /// Fills the spare buffer of 1 rectangle, with `value` in each byte.
    fn fill(sender: &mut Sender, value: u8, time: i64) {
        fill_pictures(sender, 1, value, time);
    }

    /// Item 2 of the tests: a receiver that never reads gets only the newest sample, and the
    /// replaced samples are counted.
    #[test]
    fn slow_receiver_gets_the_newest_sample() {
        let (tap, rx) = tap();
        let mut sender = Sender::new(Arc::clone(&tap.shared));
        for k in 0..10u8 {
            fill(&mut sender, k, i64::from(k));
            sender.send_picture();
        }
        sender.send(Sample::Repeat(Ticks(10)));
        assert_eq!(tap.stats().replaced, 10);
        match rx.try_recv() {
            Some(TapSample::Repeat { time }) => assert_eq!(time, Ticks(10)),
            other => panic!("expected the repeat, got {other:?}"),
        }
        fill(&mut sender, 42, 11);
        sender.send_picture();
        match rx.try_recv() {
            Some(TapSample::Picture(p)) => {
                assert_eq!(p.time, Ticks(11));
                assert!(p.bgra.iter().all(|&b| b == 42));
            }
            other => panic!("expected the picture, got {other:?}"),
        }
        assert!(rx.try_recv().is_none());
        assert_eq!(tap.stats().replaced, 10);
    }

    /// The video side never blocks: while the receiver holds the lock, the sample waits and
    /// goes out at the next flush. A blocking send on this thread would never return.
    #[test]
    fn send_does_not_block_while_the_receiver_holds_the_lock() {
        let (tap, rx) = tap();
        let mut sender = Sender::new(Arc::clone(&tap.shared));
        let held = tap.shared.slot();
        fill(&mut sender, 1, 1);
        sender.send_picture();
        fill(&mut sender, 2, 2);
        sender.send_picture();
        sender.flush();
        drop(held);
        assert_eq!(
            tap.stats().replaced,
            1,
            "the second picture replaced the first"
        );
        assert!(rx.try_recv().is_none(), "the slot is empty until a flush");
        sender.flush();
        match rx.recv_timeout(Duration::from_millis(10)) {
            Some(TapSample::Picture(p)) => assert_eq!(p.time, Ticks(2)),
            other => panic!("expected the second picture, got {other:?}"),
        }
    }

    /// The buffers go back and forth: after the first rounds no new buffer is made.
    #[test]
    fn buffers_are_reused() {
        let (tap, rx) = tap();
        let mut sender = Sender::new(Arc::clone(&tap.shared));
        let mut seen = Vec::new();
        for round in 0..50 {
            fill(&mut sender, round as u8, round);
            sender.send_picture();
            if round % 3 == 0 {
                // A slow receiver: a second picture replaces the first one.
                fill(&mut sender, round as u8, round);
                sender.send_picture();
            }
            let Some(TapSample::Picture(picture)) = rx.try_recv() else {
                panic!("round {round}: no picture");
            };
            let address = picture.bgra.as_ptr() as usize;
            if !seen.contains(&address) {
                assert!(round < 3, "round {round} made a new buffer");
                seen.push(address);
            }
        }
        assert!(seen.len() <= 3, "{} buffers", seen.len());
    }

    /// WP-AC19: a sample of 2 rectangles goes to the receiver whole, with 1 picture of each
    /// and 1 time, and its buffers come back: after the first rounds no new buffer is made.
    #[test]
    fn a_sample_of_2_rectangles_goes_whole_and_its_buffers_come_back() {
        let (tap, rx) = tap();
        let mut sender = Sender::new(Arc::clone(&tap.shared));
        let mut seen = Vec::new();
        for round in 0..30 {
            fill_pictures(&mut sender, 2, 10, round);
            sender.send_picture();
            let Some(TapSample::Picture(picture)) = rx.try_recv() else {
                panic!("round {round}: no picture");
            };
            let pictures = picture.pictures();
            assert_eq!(pictures.len(), 2);
            assert!(pictures.iter().all(|p| p.time == Ticks(round)));
            assert!(pictures[0].bgra.iter().all(|&b| b == 10));
            assert!(pictures[1].bgra.iter().all(|&b| b == 11));
            assert_eq!(picture.time, Ticks(round), "the first picture");
            for p in pictures {
                let address = p.bgra.as_ptr() as usize;
                if !seen.contains(&address) {
                    assert!(round < 2, "round {round} made a new buffer");
                    seen.push(address);
                }
            }
        }
    }

    #[test]
    fn tap_rects_hold_1_to_4_rectangles() {
        let rect = |x: u32| Rect {
            left: x,
            top: 0,
            right: x + 1,
            bottom: 1,
        };
        assert_eq!(TapRects::one(rect(3)).as_slice(), [rect(3)]);
        let four = [rect(1), rect(2), rect(3), rect(4)];
        assert_eq!(TapRects::new(&four).unwrap().as_slice(), four);
        assert_eq!(TapRects::new(&four[..2]).unwrap().as_slice(), &four[..2]);
        assert_eq!(TapRects::new(&[]), None);
        assert_eq!(TapRects::new(&[rect(0); 5]), None);
    }

    /// Errors write at most 1 log line in 10 s, and each one counts.
    #[test]
    fn errors_count() {
        let (tap, _rx) = tap();
        for _ in 0..5 {
            tap.shared.error("test");
        }
        assert_eq!(tap.stats().errors, 5);
        let first = tap.shared.last_log.load(Ordering::Relaxed);
        assert!(first > i64::MIN);
        tap.shared.error("test");
        assert_eq!(tap.shared.last_log.load(Ordering::Relaxed), first);
    }
}
