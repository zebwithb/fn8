//! The detection thread (`fn8-highlights`): it owns the detector of the game that records
//! (`fn8_highlights::GameWatch`) and the clip rule, takes the samples of the region tap, and
//! gives the plans of the automatic clips to the main loop (WP-AC7, part 1; the detector of the
//! game: WP-AC19).
//!
//! [`Worker`] is the pure core: each sample, command and quiet moment gives zero or more
//! [`Note`]s. [`run`] is the loop of the thread over any [`Samples`] source (the tap of the
//! recorder, or the pictures of a test), and [`HighlightThread`] starts it.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossbeam_channel::{Receiver, Sender};
use fn8_encode::{TapPicture, TapReceiver, TapSample};
use fn8_highlights::{
    ClipPlan, ClipPlanner, Evidence, FeedPicture, GameDetector, GameWatch, Highlight, LogOnly,
    MAX_PARTS, Place, Switches, Totals,
};
use fn8_types::Ticks;

use crate::highlights::FrameSize;
use crate::highlights::state::Work;

/// After this time with no sample in an active work, the detector forgets its state (a stall
/// of the video: the next signs are new signs).
pub const QUIET_RESET: Duration = Duration::from_secs(2);
/// A described F8 clip waits at most this long for the signs that the detector did not
/// confirm yet (a row of Valorant needs 1.5 to 2.0 s, a level of the line of Overwatch 2 up to
/// 3.0 s).
pub const DESCRIBE_WAIT: Duration = Duration::from_secs(3);
/// Fallback poll timeout used only by custom [`Samples`] sources that do not provide a
/// [`Samples::waker`].
const FALLBACK_POLL: Duration = Duration::from_millis(50);

/// A command of the main loop for the detection thread.
#[derive(Debug)]
pub enum Command {
    /// The work for the state now.
    Work(Work),
    /// The switches of the settings and the clip length (`clip.seconds`).
    Rule {
        /// The 5 switches of Settings > Highlights.
        switches: Switches,
        /// The clip length.
        length: Ticks,
    },
    /// The game that the buffer records, with its detector (`None`: no game with a detector).
    /// A new game makes a new detector; the counts of the old one come as a [`Note::Totals`].
    Game(Option<&'static GameDetector>),
    /// An F8 save of the clip that ends at this capture time (the press).
    ManualSave(Ticks),
    /// The label and the highlights of the F8 clip from `start` to `end`: a
    /// [`Note::Described`] with the same `id` comes when the detector confirmed the signs up
    /// to `end`, at the latest after [`DESCRIBE_WAIT`].
    Describe {
        /// The number that the answer carries.
        id: u64,
        /// The first video frame of the clip.
        start: Ticks,
        /// The end of the clip.
        end: Ticks,
    },
    /// The buffer stops or changes: the plans of the open groups go to `reply`, then the
    /// detector and the clip rule forget everything.
    Flush(Sender<Vec<ClipPlan>>),
    /// The thread ends.
    Stop,
}

/// What the detection thread tells the main loop, and the facts that the log needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// A clip to save into the list `Highlights`. `epoch` counts the flushes before it, so the
    /// main loop finds the ring of the buffer that recorded it.
    Plan {
        /// The plan of the clip rule.
        plan: ClipPlan,
        /// The count of the flushes before the plan.
        epoch: u64,
    },
    /// The detector found a highlight. `dropped`: the state is `Lost`, so no clip comes.
    Highlight {
        /// The highlight.
        highlight: Highlight,
        /// The numbers of the sign of the highlight, for the log.
        evidence: Evidence,
        /// The thread drops it.
        dropped: bool,
    },
    /// A thing of the detector for the log only (a highlight of the second set of Valorant, a
    /// sign that the rule of Overwatch 2 stopped): it makes no plan, no clip and no event for
    /// the app.
    LogOnly(LogOnly),
    /// The layout test of the detector started (`lost`) or stopped to fire (log only: it does
    /// not change the state of the detection).
    Layout {
        /// True while the test fires.
        lost: bool,
    },
    /// The counts of the detector since the last flush, at a flush, at a change of the game or
    /// at the end of the thread (when it read a sample).
    Totals(Totals),
    /// The pictures of the parts of frames of a new size, or the first pictures after a start
    /// or a size that the tap did not read: the size of each picture, in the order of the
    /// rectangles of the tap, and the place of the frames (`None`: the source gave no frame
    /// size, or the place of the frame size does not fit the pictures). `epoch`: as in
    /// [`Note::Plan`], so a fact of an old buffer does not change the state of a new one.
    Region {
        /// The width and the height of each picture.
        sizes: Vec<(u32, u32)>,
        /// The place of the parts in the frames ([`GameDetector::place`]).
        place: Option<Place>,
        /// The interval of the samples of the game.
        interval: Ticks,
        /// The count of the flushes before it.
        epoch: u64,
    },
    /// The tap reads no rectangle for frames of this size (a shape that the game has no place
    /// for).
    NoRegion {
        /// The content width of the frames.
        width: u32,
        /// The content height of the frames.
        height: u32,
        /// The count of the flushes before it.
        epoch: u64,
    },
    /// The black bar test of the detector changed.
    Bars {
        /// True while the test fires.
        bars: bool,
        /// The count of the flushes before it.
        epoch: u64,
    },
    /// No sample for [`QUIET_RESET`]: the detector forgot its state.
    Quiet,
    /// The answer to [`Command::Describe`]: the label and the highlights of the clip, or
    /// `None` when it shows no highlight whose switch is on.
    Described {
        /// The number of the request.
        id: u64,
        /// The plan with the label and the highlights.
        plan: Option<ClipPlan>,
    },
}

/// An F8 clip that waits for its description.
#[derive(Debug)]
struct Waiting {
    id: u64,
    start: Ticks,
    end: Ticks,
    until: Instant,
}

/// The core of the detection thread: the detector of the game, the clip rule and the state of
/// the work.
#[derive(Debug)]
pub struct Worker {
    /// The detector of the game that records (`None`: no game with a detector).
    watch: Option<GameWatch>,
    planner: ClipPlanner,
    switches: Switches,
    length: Ticks,
    work: Work,
    /// The size of each picture of the last sample; empty after a start, a reset or a
    /// `NoRegion`.
    sizes: Vec<(u32, u32)>,
    /// The frame size of the last sample, from the source.
    frame: Option<(u32, u32)>,
    /// The last result of the black bar test.
    bars: bool,
    /// The last result of the layout test (log only).
    layout: bool,
    /// The time of the last sample in an active work.
    last_sample: Option<Instant>,
    /// The count of the flushes.
    epoch: u64,
    waiting: Vec<Waiting>,
}

impl Worker {
    /// A worker that sleeps, with the switches and the clip length of the settings, and no
    /// game ([`Command::Game`] gives it one).
    pub fn new(switches: Switches, length: Ticks) -> Worker {
        Worker {
            watch: None,
            planner: ClipPlanner::new(switches, length),
            switches,
            length,
            work: Work::Sleep,
            sizes: Vec::new(),
            frame: None,
            bars: false,
            layout: false,
            last_sample: None,
            epoch: 0,
            waiting: Vec::new(),
        }
    }

    /// The work now.
    pub fn work(&self) -> Work {
        self.work
    }

    /// The game of the detector now.
    pub fn game(&self) -> Option<&'static GameDetector> {
        self.watch.as_ref().map(GameWatch::game)
    }

    /// Handles one command (not [`Command::Stop`], which ends the loop).
    pub fn command(&mut self, command: Command, now: Instant, notes: &mut Vec<Note>) {
        match command {
            Command::Work(work) => self.set_work(work, now, notes),
            Command::Rule { switches, length } => {
                self.switches = switches;
                if length == self.length {
                    self.planner.set_switches(switches);
                } else {
                    self.length = length;
                    self.planner = ClipPlanner::new(switches, length);
                }
            }
            Command::Game(game) => self.set_game(game, notes),
            Command::ManualSave(press) => {
                if self.work == Work::Watch {
                    self.planner.manual_save(press);
                }
            }
            Command::Describe { id, start, end } => {
                self.waiting.push(Waiting {
                    id,
                    start,
                    end,
                    until: now + DESCRIBE_WAIT,
                });
                self.answer(now, notes);
            }
            Command::Flush(reply) => {
                let plans = self.flush(notes);
                // A main loop that waited no more gets the plans as notes: it saves them from
                // the ring of the old buffer, or writes why it cannot.
                if let Err(unsent) = reply.send(plans) {
                    for plan in unsent.into_inner() {
                        notes.push(Note::Plan {
                            plan,
                            epoch: self.epoch - 1,
                        });
                    }
                }
            }
            Command::Stop => {}
        }
    }

    /// A new game: the counts of the old detector, then a new detector for the game (no
    /// change for the same game). The clip rule starts empty.
    fn set_game(&mut self, game: Option<&'static GameDetector>, notes: &mut Vec<Note>) {
        if self.game().map(|g| g.game) == game.map(|g| g.game) {
            return;
        }
        self.forget(notes);
        self.push_totals(notes);
        self.watch = game.map(GameWatch::new);
        self.planner.reset();
        self.sizes.clear();
    }

    /// The plans of the open groups (only while watching), then a reset of the detector and
    /// the clip rule. Each waiting F8 clip gets its answer first.
    fn flush(&mut self, notes: &mut Vec<Note>) -> Vec<ClipPlan> {
        self.answer_all(notes);
        let mut plans = Vec::new();
        if self.work == Work::Watch {
            while let Some(plan) = self.planner.poll(Ticks(i64::MAX)) {
                plans.push(plan);
            }
        }
        self.reset_all(notes);
        self.push_totals(notes);
        self.epoch += 1;
        self.last_sample = None;
        plans
    }

    fn reset_all(&mut self, notes: &mut Vec<Note>) {
        self.forget(notes);
        self.planner.reset();
        self.sizes.clear();
    }

    /// The end of the thread: the totals since the last flush.
    pub fn stop(&mut self, notes: &mut Vec<Note>) {
        self.push_totals(notes);
    }

    /// A [`Note::Totals`] with the counts since the last flush, if the detector read a sample.
    fn push_totals(&mut self, notes: &mut Vec<Note>) {
        if let Some(watch) = &mut self.watch {
            let totals = watch.take_totals();
            if totals.samples() > 0 {
                notes.push(Note::Totals(totals));
            }
        }
    }

    /// The detector forgets its state, its black bar window and its layout window; its counts
    /// stay for the totals.
    fn forget(&mut self, notes: &mut Vec<Note>) {
        if let Some(watch) = &mut self.watch {
            watch.reset();
        }
        self.clear_bars(notes);
        if std::mem::take(&mut self.layout) {
            notes.push(Note::Layout { lost: false });
        }
    }

    fn set_work(&mut self, work: Work, now: Instant, notes: &mut Vec<Note>) {
        if work == self.work {
            return;
        }
        let before = self.work;
        self.work = work;
        self.last_sample = None;
        match work {
            Work::Sleep => {
                self.answer_all(notes);
                self.reset_all(notes);
            }
            // The black bar test goes on with the same pictures; the clip rule starts empty.
            Work::Watch if before == Work::Bars => self.planner.reset(),
            Work::Watch | Work::Shape => {
                self.forget(notes);
                self.planner.reset();
            }
            Work::Bars => self.planner.reset(),
        }
        self.answer(now, notes);
    }

    /// The pictures of one sample (new pictures, or the last ones again for a `Repeat`), one
    /// for each rectangle that the tap reads, in their order, from frames of the size `frame`
    /// (`None`: not known; the pictures are then the parts of the game only). A new size gives
    /// the detector the place of the parts in the frame ([`GameWatch::set_place`]).
    pub fn picture(
        &mut self,
        pictures: &[FeedPicture],
        frame: Option<(u32, u32)>,
        now: Instant,
        notes: &mut Vec<Note>,
    ) {
        if self.work == Work::Sleep {
            return;
        }
        let Some(interval) = self.watch.as_ref().map(|w| w.game().interval) else {
            return;
        };
        self.last_sample = Some(now);
        let new_size = frame != self.frame
            || self.sizes.len() != pictures.len()
            || self
                .sizes
                .iter()
                .zip(pictures)
                .any(|(&size, p)| size != (p.width, p.height));
        if new_size {
            if !self.sizes.is_empty() {
                self.forget(notes);
            }
            self.sizes.clear();
            self.sizes
                .extend(pictures.iter().map(|p| (p.width, p.height)));
            self.frame = frame;
            let mut place = None;
            if let Some(watch) = &mut self.watch {
                place = frame
                    .and_then(|(width, height)| watch.game().place(width, height))
                    .filter(|p| p.fits(self.sizes.iter().copied()));
                watch.set_place(place);
            }
            notes.push(Note::Region {
                sizes: self.sizes.clone(),
                place,
                interval,
                epoch: self.epoch,
            });
        }
        if self.work == Work::Shape {
            return;
        }
        let Some(watch) = &mut self.watch else {
            return;
        };
        let watching = self.work == Work::Watch;
        // A sample that the detector cannot read gives no highlight: the state stays, and the
        // next sample counts.
        if let Ok(found) = watch.sample(pictures) {
            for &(highlight, evidence) in found {
                notes.push(Note::Highlight {
                    highlight,
                    evidence,
                    dropped: !watching,
                });
                if watching {
                    self.planner.push(highlight);
                }
            }
        }
        // The things for the log only and the layout test change no work.
        notes.extend(watch.log_only().iter().map(|&item| Note::LogOnly(item)));
        let lost = watch.layout_lost();
        let bars = watch.no_detection();
        let complete = watch.complete_before();
        if lost != self.layout {
            self.layout = lost;
            notes.push(Note::Layout { lost });
        }
        if bars != self.bars {
            self.bars = bars;
            notes.push(Note::Bars {
                bars,
                epoch: self.epoch,
            });
        }
        if watching {
            while let Some(plan) = self.planner.poll(complete) {
                notes.push(Note::Plan {
                    plan,
                    epoch: self.epoch,
                });
            }
        } else {
            self.planner.reset();
        }
        self.answer(now, notes);
    }

    /// The tap reads no rectangle for frames of `width` x `height`.
    pub fn no_region(&mut self, width: u32, height: u32, now: Instant, notes: &mut Vec<Note>) {
        if self.work == Work::Sleep {
            return;
        }
        self.last_sample = Some(now);
        self.forget(notes);
        self.sizes.clear();
        notes.push(Note::NoRegion {
            width,
            height,
            epoch: self.epoch,
        });
    }

    /// The detector forgot its black bar window: the test no longer fires.
    fn clear_bars(&mut self, notes: &mut Vec<Note>) {
        if std::mem::take(&mut self.bars) {
            notes.push(Note::Bars {
                bars: false,
                epoch: self.epoch,
            });
        }
    }

    /// No sample came: after [`QUIET_RESET`] in an active work the detector forgets its state
    /// (the clip rule keeps its open group: the ring goes on). Late F8 clips get their
    /// answer.
    pub fn quiet(&mut self, now: Instant, notes: &mut Vec<Note>) {
        if matches!(self.work, Work::Watch | Work::Bars)
            && self
                .last_sample
                .is_some_and(|at| now.saturating_duration_since(at) >= QUIET_RESET)
        {
            self.last_sample = None;
            self.forget(notes);
            self.sizes.clear();
            notes.push(Note::Quiet);
        }
        self.answer(now, notes);
    }

    /// The earliest timer deadline (`QUIET_RESET` after the last sample, or the earliest
    /// pending `Command::Describe` timeout), or `None` when no timer is active.
    pub fn next_deadline(&self) -> Option<Instant> {
        let quiet = matches!(self.work, Work::Watch | Work::Bars)
            .then_some(self.last_sample)
            .flatten()
            .map(|at| at + QUIET_RESET);
        let describe = self.waiting.iter().map(|w| w.until).min();
        match (quiet, describe) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Answers each waiting F8 clip whose signs are all confirmed, or whose wait is over.
    fn answer(&mut self, now: Instant, notes: &mut Vec<Note>) {
        if self.waiting.is_empty() {
            return;
        }
        let complete = self
            .watch
            .as_ref()
            .map_or(Ticks(i64::MAX), GameWatch::complete_before);
        let watching = self.work == Work::Watch;
        let mut i = 0;
        while i < self.waiting.len() {
            let waiting = &self.waiting[i];
            if !watching || complete > waiting.end || now >= waiting.until {
                let waiting = self.waiting.swap_remove(i);
                notes.push(self.described(&waiting));
            } else {
                i += 1;
            }
        }
    }

    fn answer_all(&mut self, notes: &mut Vec<Note>) {
        for waiting in std::mem::take(&mut self.waiting) {
            notes.push(self.described(&waiting));
        }
    }

    fn described(&self, waiting: &Waiting) -> Note {
        Note::Described {
            id: waiting.id,
            plan: self.planner.describe(waiting.start, waiting.end),
        }
    }
}

/// One sample of a region tap, with the picture type of the source.
#[derive(Debug)]
pub enum Sample<P> {
    /// New pictures.
    Picture(P),
    /// The last pictures again at this time (a still screen).
    Repeat(Ticks),
    /// No rectangle for frames of this size.
    NoRegion {
        /// The content width of the frames.
        width: u32,
        /// The content height of the frames.
        height: u32,
    },
}

/// The pictures of the parts of one sample as the detector reads them: 1 to
/// [`MAX_PARTS`], with no allocation.
#[derive(Clone, Copy, Debug)]
pub struct Pictures<'a> {
    len: usize,
    items: [FeedPicture<'a>; MAX_PARTS],
}

impl<'a> Pictures<'a> {
    /// No picture.
    pub fn new() -> Pictures<'a> {
        let none = FeedPicture {
            bgra: &[],
            width: 0,
            height: 0,
            stride: 0,
            at: Ticks::ZERO,
        };
        Pictures {
            len: 0,
            items: [none; MAX_PARTS],
        }
    }

    /// Adds a picture; a picture after the first [`MAX_PARTS`] is dropped.
    pub fn push(&mut self, picture: FeedPicture<'a>) {
        if self.len < MAX_PARTS {
            self.items[self.len] = picture;
            self.len += 1;
        }
    }

    /// The pictures in their order.
    pub fn as_slice(&self) -> &[FeedPicture<'a>] {
        &self.items[..self.len]
    }
}

impl Default for Pictures<'_> {
    fn default() -> Self {
        Pictures::new()
    }
}

/// The pictures of a sample that the thread keeps until the next sample comes.
pub trait RegionImage: Send {
    /// The pictures as the detector reads them, one for each part, with the capture time
    /// `at`.
    fn pictures(&self, at: Ticks) -> Pictures<'_>;
    /// The capture time of the pictures.
    fn time(&self) -> Ticks;
}

/// Where the thread takes its samples: the region tap, or the pictures of a test.
pub trait Samples: Send {
    /// The picture type.
    type Image: RegionImage;
    /// The next sample, or `None` after `timeout` (or a wake).
    fn recv(&mut self, timeout: Duration) -> Option<Sample<Self::Image>>;
    /// The next sample, sleeping until a sample, a wake, or `timeout` (`None`: wait until a
    /// sample or a wake arrives). Defaults to bounded [`Self::recv`] with [`FALLBACK_POLL`].
    fn recv_wait(&mut self, timeout: Option<Duration>) -> Option<Sample<Self::Image>> {
        self.recv(timeout.unwrap_or(FALLBACK_POLL))
    }
    /// Optional wake handle that interrupts a blocked [`Self::recv_wait`] immediately when a
    /// command is sent. When `Some`, the worker sleeps until its exact next deadline with no
    /// 50 ms poll.
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        None
    }
    /// The size of the frames of the last [`Sample::Picture`] (`None`: not known; the
    /// pictures are then the parts of the game only, at the place of a 16:9 frame).
    fn frame(&self) -> Option<(u32, u32)> {
        None
    }
}

impl RegionImage for TapPicture {
    fn pictures(&self, at: Ticks) -> Pictures<'_> {
        let mut out = Pictures::new();
        for p in TapPicture::pictures(self) {
            out.push(FeedPicture {
                bgra: &p.bgra,
                width: p.width,
                height: p.height,
                stride: p.stride,
                at,
            });
        }
        out
    }

    fn time(&self) -> Ticks {
        self.time
    }
}

/// The samples of the region tap of the recorder, with the frame size of the last call of its
/// region function ([`FrameSize`]: the region function of the tap writes it before the tap
/// copies the pictures of that size).
pub struct TapSource {
    receiver: TapReceiver,
    frames: Arc<FrameSize>,
}

impl TapSource {
    /// The samples of `receiver`, with the frame size that the region function of its tap
    /// writes into `frames`.
    pub fn new(receiver: TapReceiver, frames: Arc<FrameSize>) -> TapSource {
        TapSource { receiver, frames }
    }
}

impl Samples for TapSource {
    type Image = TapPicture;

    fn recv(&mut self, timeout: Duration) -> Option<Sample<TapPicture>> {
        self.recv_wait(Some(timeout))
    }

    fn recv_wait(&mut self, timeout: Option<Duration>) -> Option<Sample<TapPicture>> {
        Some(match self.receiver.recv_wait(timeout)? {
            TapSample::Picture(picture) => Sample::Picture(picture),
            TapSample::Repeat { time } => Sample::Repeat(time),
            TapSample::NoRegion { width, height, .. } => Sample::NoRegion { width, height },
        })
    }

    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        Some(self.receiver.waker())
    }

    fn frame(&self) -> Option<(u32, u32)> {
        self.frames.get()
    }
}

/// The loop of the detection thread. While its work is [`Work::Sleep`], it blocks on the
/// command channel and reads no sample. Otherwise it reads pending commands and then sleeps
/// until the next sample, a command wakeup (when the source provides [`Samples::waker`]), or
/// [`Worker::next_deadline`]. It keeps the last picture until the next one comes, so the tap
/// works with 2 buffers. Each note goes to `notify`. It returns at [`Command::Stop`] or when
/// the command channel closes, with its busy time: the wall time of its work, not of its
/// waits.
pub fn run<S: Samples>(
    mut source: S,
    commands: &Receiver<Command>,
    mut worker: Worker,
    notify: &dyn Fn(Note),
) -> Duration {
    let has_waker = source.waker().is_some();
    let mut last: Option<S::Image> = None;
    // The frame size of `last`.
    let mut last_frame: Option<(u32, u32)> = None;
    let mut notes = Vec::new();
    let mut busy = Duration::ZERO;
    loop {
        let command = if worker.work() == Work::Sleep {
            last = None;
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return busy,
            }
        } else {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(crossbeam_channel::TryRecvError::Empty) => None,
                Err(crossbeam_channel::TryRecvError::Disconnected) => return busy,
            }
        };
        let started;
        if let Some(command) = command {
            if matches!(command, Command::Stop) {
                worker.stop(&mut notes);
                for note in notes.drain(..) {
                    notify(note);
                }
                return busy;
            }
            started = Instant::now();
            worker.command(command, started, &mut notes);
        } else {
            let now = Instant::now();
            let wait = match worker.next_deadline() {
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(now);
                    Some(if has_waker {
                        left
                    } else {
                        left.min(FALLBACK_POLL)
                    })
                }
                None if has_waker => None,
                None => Some(FALLBACK_POLL),
            };
            let sample = source.recv_wait(wait);
            started = Instant::now();
            match sample {
                Some(Sample::Picture(picture)) => {
                    last_frame = source.frame();
                    let image = last.insert(picture);
                    let pictures = image.pictures(image.time());
                    worker.picture(pictures.as_slice(), last_frame, started, &mut notes);
                }
                Some(Sample::Repeat(time)) => match &last {
                    Some(image) => worker.picture(
                        image.pictures(time).as_slice(),
                        last_frame,
                        started,
                        &mut notes,
                    ),
                    None => worker.quiet(started, &mut notes),
                },
                Some(Sample::NoRegion { width, height }) => {
                    last = None;
                    worker.no_region(width, height, started, &mut notes);
                }
                None => {
                    if worker.next_deadline().is_some_and(|d| started >= d) {
                        worker.quiet(started, &mut notes);
                    }
                }
            }
        }
        for note in notes.drain(..) {
            notify(note);
        }
        busy += started.elapsed();
    }
}

/// What the detection thread cost, at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThreadCost {
    /// The CPU time of the thread (user and kernel) that Windows counted. Windows counts it
    /// at its clock ticks (15.6 ms), so short work between 2 ticks can count as 0.
    pub cpu: Duration,
    /// The wall time of the work of the thread, from each sample or command to its last
    /// note: an upper bound of its CPU time (a waiting thread counts too).
    pub busy: Duration,
}

/// The detection thread of the recorder.
pub struct HighlightThread {
    commands: Sender<Command>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    thread: Option<JoinHandle<ThreadCost>>,
}

impl HighlightThread {
    /// Starts the thread `fn8-highlights` with a priority below normal. It sleeps until a
    /// [`Command::Work`] wakes it. `notify` gets each [`Note`] on the thread.
    pub fn start<S: Samples + 'static>(
        source: S,
        switches: Switches,
        length: Ticks,
        notify: Arc<dyn Fn(Note) + Send + Sync>,
    ) -> anyhow::Result<HighlightThread> {
        let wake = source.waker();
        let (commands, receiver) = crossbeam_channel::unbounded();
        let thread = std::thread::Builder::new()
            .name("fn8-highlights".into())
            .spawn(move || {
                below_normal_priority();
                let busy = run(
                    source,
                    &receiver,
                    Worker::new(switches, length),
                    notify.as_ref(),
                );
                ThreadCost {
                    cpu: thread_cpu_time(),
                    busy,
                }
            })
            .context("cannot start the highlights thread")?;
        Ok(HighlightThread {
            commands,
            wake,
            thread: Some(thread),
        })
    }

    fn wake_worker(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    /// Sends `command` to the thread and wakes it immediately if waiting for a sample.
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        self.wake_worker();
    }

    /// The plans of the open groups, then the detector and the clip rule forget everything.
    /// Waits at most `timeout` for the answer; `None` when it did not come (the plans then
    /// come later as [`Note::Plan`] with the old epoch).
    pub fn flush(&self, timeout: Duration) -> Option<Vec<ClipPlan>> {
        let (reply, answer) = crossbeam_channel::bounded(1);
        self.commands.send(Command::Flush(reply)).ok()?;
        self.wake_worker();
        answer.recv_timeout(timeout).ok()
    }

    /// Ends the thread and returns its cost.
    pub fn stop(mut self) -> ThreadCost {
        let _ = self.commands.send(Command::Stop);
        self.wake_worker();
        self.thread
            .take()
            .and_then(|thread| thread.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for HighlightThread {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        self.wake_worker();
    }
}

/// Lowers the priority of the calling thread to below normal (CPU only).
fn below_normal_priority() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: changes the priority of the calling thread only; the pseudo handle is valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } {
        tracing::warn!("the highlights thread keeps its priority: {e}");
    }
}

/// The CPU time (user and kernel) of the calling thread.
pub fn thread_cpu_time() -> Duration {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let mut times = [FILETIME::default(); 4];
    let [creation, exit, kernel, user] = &mut times;
    // SAFETY: the pseudo handle of the calling thread is valid; the 4 out pointers point to
    // local `FILETIME` values.
    let ok = unsafe { GetThreadTimes(GetCurrentThread(), creation, exit, kernel, user) };
    if ok.is_err() {
        return Duration::ZERO;
    }
    let ticks = |t: &FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use fn8_highlights::synthetic::overwatch::{PartCanvas, edge, level_line};
    use fn8_highlights::synthetic::{Canvas, Row};
    use fn8_highlights::{KillFeedRule, SAMPLE_INTERVAL, StopKind, WAIT, detector_for};
    use fn8_types::highlight::{HighlightKind, HighlightLabel};

    use super::*;

    fn secs(s: f64) -> Ticks {
        Ticks((s * Ticks::PER_SECOND as f64).round() as i64)
    }

    fn kill_on() -> Switches {
        Switches {
            kill: true,
            ..Switches::default()
        }
    }

    /// The pictures of a kill feed: an own kill row at row place 0 from 10.0 s to 15.0 s, and
    /// one at row place 1 from 19.0 s to 24.0 s (9 s apart), as the samples of 2 each second.
    fn two_kills(at: f64) -> Canvas {
        two_kills_at(at, (410, 252))
    }

    /// The sample times from `from` to `to` (not included), 2 each second.
    fn times(from: f64, to: f64) -> Vec<f64> {
        let step = SAMPLE_INTERVAL.as_secs_f64();
        (0..)
            .map(|i| from + f64::from(i) * step)
            .take_while(|&t| t < to)
            .collect()
    }

    /// Feeds `pictures` at their times to `worker` and gives each note with the time of its
    /// sample.
    fn feed(
        worker: &mut Worker,
        samples: &[f64],
        picture: impl Fn(f64) -> Canvas,
    ) -> Vec<(f64, Note)> {
        let now = Instant::now();
        let mut out = Vec::new();
        for &t in samples {
            let canvas = picture(t);
            let mut notes = Vec::new();
            worker.picture(&[canvas.picture(secs(t))], None, now, &mut notes);
            out.extend(notes.into_iter().map(|n| (t, n)));
        }
        out
    }

    fn plans(notes: &[(f64, Note)]) -> Vec<(f64, ClipPlan)> {
        notes
            .iter()
            .filter_map(|(t, note)| match note {
                Note::Plan { plan, .. } => Some((*t, plan.clone())),
                _ => None,
            })
            .collect()
    }

    fn highlights(notes: &[(f64, Note)]) -> Vec<(f64, Highlight, bool)> {
        notes
            .iter()
            .filter_map(|(t, note)| match note {
                Note::Highlight {
                    highlight, dropped, ..
                } => Some((*t, *highlight, *dropped)),
                _ => None,
            })
            .collect()
    }

    /// A worker that watches Valorant (the game of the kill feed of [`Canvas`]).
    fn watching(switches: Switches) -> Worker {
        let mut worker = Worker::new(switches, Ticks::from_secs(30));
        let mut notes = Vec::new();
        worker.command(
            Command::Game(detector_for("VALORANT")),
            Instant::now(),
            &mut notes,
        );
        worker.set_work(Work::Watch, Instant::now(), &mut notes);
        worker
    }

    /// The time of the sample that confirms a row whose first sample is at `first`: the
    /// sample number `hold` of the rule.
    fn confirmed(first: f64) -> f64 {
        let hold = KillFeedRule::default().hold.max(2);
        first + f64::from(hold - 1) * SAMPLE_INTERVAL.as_secs_f64()
    }

    /// The first sample at or after the end of the wait of a highlight at `at` (no row
    /// waits): its time is the last sample, so `complete_before` passes the end.
    fn after_wait(at: f64) -> f64 {
        let end = at + WAIT.as_secs_f64();
        times(0.0, 100.0)
            .into_iter()
            .find(|&t| t >= end - 1e-9 && t >= confirmed(at))
            .unwrap()
    }

    /// WP-AC7, test 1: 2 kills with 9 s between them give the plans `KILL` and `2 KILLS`, at
    /// the times of the rule, and each highlight has the time of the first sample of its row.
    #[test]
    fn two_kills_9_s_apart_give_kill_then_2_kills_at_the_times_of_the_rule() {
        let mut worker = watching(kill_on());
        let notes = feed(&mut worker, &times(0.0, 40.0), two_kills);
        let found = highlights(&notes);
        assert_eq!(found.len(), 2, "{found:?}");
        let (a, b) = (found[0].1, found[1].1);
        assert_eq!((a.kind, a.at), (HighlightKind::Kill, secs(10.0)));
        assert_eq!((b.kind, b.at), (HighlightKind::Kill, secs(19.0)));
        assert_eq!(found[0].0, confirmed(10.0));
        assert_eq!(found[1].0, confirmed(19.0));
        assert!(!found[0].2 && !found[1].2);

        let plans = plans(&notes);
        assert_eq!(plans.len(), 2, "{plans:?}");
        let (t1, kill) = &plans[0];
        assert_eq!(*t1, after_wait(10.0));
        assert_eq!(kill.label, HighlightLabel::Kill);
        assert_eq!(kill.end, secs(10.0) + WAIT);
        assert_eq!(kill.start, kill.end - Ticks::from_secs(30));
        let (t2, two) = &plans[1];
        assert_eq!(*t2, after_wait(19.0));
        assert_eq!(two.label, HighlightLabel::Kills { count: 2 });
        assert_eq!(two.end, secs(19.0) + WAIT);
        assert_eq!(two.highlights, vec![a, b]);
        assert!(notes.iter().all(|(_, n)| match n {
            Note::Plan { epoch, .. } => *epoch == 0,
            _ => true,
        }));
    }

    /// WP-AC7, test 1: new switches apply to the groups that are not closed. With the default
    /// switches (`Kill` off), a lone kill gives no clip and 2 kills give `2 KILLS`.
    #[test]
    fn new_switches_apply() {
        let mut worker = watching(kill_on());
        let mut notes = Vec::new();
        worker.command(
            Command::Rule {
                switches: Switches::default(),
                length: Ticks::from_secs(30),
            },
            Instant::now(),
            &mut notes,
        );
        let notes = feed(&mut worker, &times(0.0, 40.0), two_kills);
        let plans = plans(&notes);
        assert_eq!(plans.len(), 1, "{plans:?}");
        assert_eq!(plans[0].1.label, HighlightLabel::Kills { count: 2 });
    }

    /// WP-AC7, test 1: while the state is `Lost` (black bars) the thread drops each highlight
    /// and gives no plan; in `Sleep` and in `Shape` it does no detector work.
    #[test]
    fn no_plan_while_lost_and_no_work_while_asleep() {
        let mut worker = watching(kill_on());
        worker.set_work(Work::Bars, Instant::now(), &mut Vec::new());
        let notes = feed(&mut worker, &times(0.0, 40.0), two_kills);
        let found = highlights(&notes);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|(_, _, dropped)| *dropped));
        assert!(plans(&notes).is_empty());
        // Back to watching: the dropped highlights stay out of later clips.
        worker.set_work(Work::Watch, Instant::now(), &mut Vec::new());
        let later = feed(&mut worker, &times(40.0, 60.0), |_| Canvas::new(410, 252));
        assert!(plans(&later).is_empty());

        for work in [Work::Sleep, Work::Shape] {
            let mut worker = watching(kill_on());
            worker.set_work(work, Instant::now(), &mut Vec::new());
            let notes = feed(&mut worker, &times(0.0, 40.0), two_kills);
            assert!(highlights(&notes).is_empty(), "{work:?}");
            assert!(plans(&notes).is_empty(), "{work:?}");
            let regions = notes
                .iter()
                .filter(|(_, n)| matches!(n, Note::Region { .. }))
                .count();
            assert_eq!(regions, usize::from(work == Work::Shape), "{work:?}");
        }
    }

    /// WP-AC7, test 1: a flush gives the plan of the open group, and the detector forgets
    /// the rows: a row that shows across the flush counts from the first sample after it.
    #[test]
    fn a_flush_gives_the_open_group_and_forgets_the_rows() {
        let mut worker = watching(kill_on());
        // The kill is confirmed, its wait is open.
        let notes = feed(&mut worker, &times(0.0, 12.0), two_kills);
        assert_eq!(highlights(&notes).len(), 1);
        let (reply, answer) = crossbeam_channel::bounded(1);
        let mut flushed = Vec::new();
        worker.command(Command::Flush(reply), Instant::now(), &mut flushed);
        let open = answer.try_recv().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].end, secs(10.0) + WAIT);

        // The second row shows from 19.0 s; the flush comes at 20.0 s.
        let mut worker = watching(kill_on());
        feed(&mut worker, &times(18.0, 20.0), two_kills);
        let (reply, _answer) = crossbeam_channel::bounded(1);
        worker.command(Command::Flush(reply), Instant::now(), &mut Vec::new());
        let notes = feed(&mut worker, &times(20.0, 24.0), two_kills);
        let found = highlights(&notes);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1.at, secs(20.0));
        // Notes after the flush carry the next epoch.
        let later = feed(&mut worker, &times(24.0, 40.0), two_kills);
        assert!(later.iter().all(|(_, n)| match n {
            Note::Plan { epoch, .. } => *epoch == 1,
            _ => true,
        }));
        assert_eq!(plans(&later).len(), 1);
    }

    /// An F8 clip that holds each highlight of a group stops its automatic clip, and the F8
    /// clip gets the label and the highlights of its seconds once the rows are confirmed.
    #[test]
    fn an_f8_clip_gets_the_label_and_stops_the_automatic_clip() {
        let mut worker = watching(kill_on());
        let now = Instant::now();
        feed(&mut worker, &times(0.0, 11.0), two_kills);
        let mut notes = Vec::new();
        let press = secs(11.0);
        worker.command(Command::ManualSave(press), now, &mut notes);
        worker.command(
            Command::Describe {
                id: 7,
                start: press - Ticks::from_secs(30),
                end: press,
            },
            now,
            &mut notes,
        );
        // The row of 10.0 s is not confirmed yet at 11.0 s: no answer.
        assert!(notes.is_empty(), "{notes:?}");
        let later = feed(&mut worker, &times(11.0, 18.0), two_kills);
        let described: Vec<&Note> = later
            .iter()
            .map(|(_, n)| n)
            .filter(|n| matches!(n, Note::Described { .. }))
            .collect();
        let [
            Note::Described {
                id: 7,
                plan: Some(plan),
            },
        ] = described.as_slice()
        else {
            panic!("{later:?}");
        };
        assert_eq!(plan.label, HighlightLabel::Kill);
        assert_eq!(plan.marks()[0].at_ms, 29_000);
        assert!(plans(&later).is_empty(), "the F8 clip holds the kill");
    }

    /// WP-AC13, addition of 2026-12-07, test 1: a highlight of the second set of numbers (a
    /// box score from 0.20 to 0.30) gives its log note, and no highlight, no plan and no hold of
    /// `complete_before`.
    #[test]
    fn a_highlight_of_the_second_set_gives_its_note_and_no_plan() {
        let mut worker = watching(kill_on());
        let weak = |t: f64| {
            let mut canvas = Canvas::new(410, 252);
            if (10.0..15.0).contains(&t) {
                canvas.row(0, Row::kill().weak_box());
            }
            canvas
        };
        let now = Instant::now();
        let mut notes = Vec::new();
        for t in times(0.0, 30.0) {
            let canvas = weak(t);
            let mut new = Vec::new();
            worker.picture(&[canvas.picture(secs(t))], None, now, &mut new);
            // The rule has no row, so nothing waits.
            let watch = worker.watch.as_ref().unwrap();
            assert_eq!(watch.complete_before(), secs(t) + Ticks(1));
            notes.extend(new.into_iter().map(|n| (t, n)));
        }
        let second: Vec<(f64, Highlight)> = notes
            .iter()
            .filter_map(|(t, n)| match n {
                Note::LogOnly(LogOnly::SecondSet(highlight, evidence)) => {
                    assert_eq!(evidence.samples, 4);
                    Some((*t, *highlight))
                }
                _ => None,
            })
            .collect();
        assert_eq!(second.len(), 1, "{notes:?}");
        assert_eq!(
            (second[0].1.kind, second[0].1.at),
            (HighlightKind::Kill, secs(10.0))
        );
        assert!(highlights(&notes).is_empty());
        assert!(plans(&notes).is_empty());

        // A strong row gives both notes, and the highlight carries the numbers of its row.
        let mut worker = watching(kill_on());
        let notes = feed(&mut worker, &times(0.0, 30.0), two_kills);
        let evidence: Vec<_> = notes
            .iter()
            .filter_map(|(_, n)| match n {
                Note::Highlight {
                    evidence: Evidence::Row(evidence),
                    ..
                } => Some(*evidence),
                _ => None,
            })
            .collect();
        assert_eq!(evidence.len(), 2);
        assert!(evidence.iter().all(|e| e.samples == 4 && e.strong == 4));
        let second = notes
            .iter()
            .filter(|(_, n)| matches!(n, Note::LogOnly(LogOnly::SecondSet(..))))
            .count();
        assert_eq!(second, 2);
        assert_eq!(plans(&notes).len(), 2);
    }

    /// WP-AC13, addition of 2026-12-07, test 1: the layout test gives a log note when it starts
    /// and when it stops, and it changes no work and gives no `Bars` note.
    #[test]
    fn a_change_of_the_layout_test_gives_its_note_and_no_change_of_the_work() {
        let mut worker = watching(kill_on());
        // Rows of other players 38 px to the right of their usual place for 15 s, then at
        // their usual place.
        let notes = feed(&mut worker, &times(0.0, 25.0), |t| {
            let dx = if t < 15.0 { 38 } else { 0 };
            let mut canvas = Canvas::new(410, 252);
            canvas.row(0, Row::other().moved(dx));
            canvas.row(1, Row::other().moved(dx));
            canvas
        });
        let layout: Vec<(f64, bool)> = notes
            .iter()
            .filter_map(|(t, n)| match n {
                Note::Layout { lost } => Some((*t, *lost)),
                _ => None,
            })
            .collect();
        // The 20th sample with a row fires it; the 4th good sample stops it.
        assert_eq!(layout, [(9.5, true), (16.5, false)]);
        assert_eq!(worker.work(), Work::Watch);
        assert!(!notes.iter().any(|(_, n)| matches!(n, Note::Bars { .. })));
        assert!(plans(&notes).is_empty() && highlights(&notes).is_empty());

        // A reset of the detector while the test fires ends it with a note.
        let mut worker = watching(kill_on());
        feed(&mut worker, &times(0.0, 12.0), |_| {
            let mut canvas = Canvas::new(410, 252);
            canvas.row(0, Row::other().moved(38));
            canvas
        });
        let mut notes = Vec::new();
        worker.set_work(Work::Shape, Instant::now(), &mut notes);
        assert_eq!(notes, [Note::Layout { lost: false }]);
    }

    /// WP-AC13, addition of 2026-12-07, test 1: the totals of the detector come at a flush,
    /// counted across the resets of the detector, and at the end of the thread.
    #[test]
    fn the_totals_come_at_a_flush_and_at_the_end() {
        let mut worker = watching(kill_on());
        feed(&mut worker, &times(0.0, 20.0), two_kills);
        // A quiet moment resets the detector; its counts stay in the totals.
        let mut notes = Vec::new();
        worker.quiet(Instant::now() + QUIET_RESET, &mut notes);
        assert!(notes.contains(&Note::Quiet));
        feed(&mut worker, &times(20.0, 30.0), two_kills);
        let (reply, _answer) = crossbeam_channel::bounded(1);
        let mut notes = Vec::new();
        worker.command(Command::Flush(reply), Instant::now(), &mut notes);
        let totals: Vec<_> = notes
            .iter()
            .filter_map(|n| match n {
                Note::Totals(Totals::Valorant(t)) => Some(*t),
                _ => None,
            })
            .collect();
        let [t] = totals.as_slice() else {
            panic!("{notes:?}");
        };
        assert_eq!(t.samples, 60);
        // The kill of 10.0 s; the row of 19.0 s starts again after the reset at 20.0 s and
        // gives its kill at 20.0 s.
        assert_eq!(t.highlights, 2);
        assert_eq!(t.second_set, 2);

        // No sample since the flush: no totals at the end. Samples: totals at the end.
        let mut notes = Vec::new();
        worker.stop(&mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        feed(&mut worker, &times(40.0, 42.0), two_kills);
        worker.stop(&mut notes);
        assert!(matches!(notes.as_slice(), [Note::Totals(t)] if t.samples() == 4));
    }

    /// The 2 parts of Overwatch 2 at 1080p: a line of `level` (0: none) in the notice part,
    /// and the edge of a view in the band part.
    fn overwatch_parts(level: u8, view: bool) -> (PartCanvas, PartCanvas) {
        let mut notice = PartCanvas::notice(422, 198);
        if level > 0 {
            notice.draw(&level_line(level));
        }
        let mut band = PartCanvas::band(540, 49);
        if view {
            band.draw(&edge());
        }
        (notice, band)
    }

    /// Feeds the 2 parts of Overwatch 2 at 4 samples each second from `from` to `to` (not
    /// included) to `worker`, with `parts(t)` for each sample, and gives each note with the
    /// time of its sample.
    fn feed_overwatch(
        worker: &mut Worker,
        from: f64,
        to: f64,
        parts: impl Fn(f64) -> (u8, bool),
    ) -> Vec<(f64, Note)> {
        let now = Instant::now();
        let mut out = Vec::new();
        let mut t = from;
        while t < to - 1e-9 {
            let (level, view) = parts(t);
            let (notice, band) = overwatch_parts(level, view);
            let mut notes = Vec::new();
            worker.picture(
                &[notice.picture(secs(t)), band.picture(secs(t))],
                Some((1920, 1080)),
                now,
                &mut notes,
            );
            out.extend(notes.into_iter().map(|n| (t, n)));
            t += 0.25;
        }
        out
    }

    /// A worker that watches Overwatch 2 with the default switches (`Multi-kill` on).
    fn watching_overwatch() -> Worker {
        let mut worker = Worker::new(Switches::default(), Ticks::from_secs(30));
        let mut notes = Vec::new();
        worker.command(
            Command::Game(detector_for("Overwatch")),
            Instant::now(),
            &mut notes,
        );
        worker.set_work(Work::Watch, Instant::now(), &mut notes);
        worker
    }

    /// WP-AC19, test 14: the kills of a moment of the line of Overwatch 2 (level 2, then level
    /// 3) give 1 plan with the label of the level and 3 marks; each kill has the numbers of
    /// its line.
    #[test]
    fn the_kills_of_a_moment_give_1_plan_with_the_label_of_the_level() {
        let mut worker = watching_overwatch();
        let notes = feed_overwatch(&mut worker, 0.0, 30.0, |t| {
            let level = if (10.0..11.0).contains(&t) {
                2
            } else if (11.0..12.5).contains(&t) {
                3
            } else {
                0
            };
            (level, false)
        });
        let regions: Vec<&Note> = notes
            .iter()
            .map(|(_, n)| n)
            .filter(|n| matches!(n, Note::Region { .. }))
            .collect();
        assert_eq!(
            regions,
            [&Note::Region {
                sizes: vec![(422, 198), (540, 49)],
                place: detector_for("Overwatch").unwrap().place(1920, 1080),
                interval: Ticks::from_millis(250),
                epoch: 0,
            }]
        );
        let found = highlights(&notes);
        let kills: Vec<Ticks> = found.iter().map(|(_, h, _)| h.at).collect();
        assert_eq!(kills, [secs(10.0), secs(10.0), secs(11.0)]);
        assert!(notes.iter().all(|(_, n)| match n {
            Note::Highlight { evidence, .. } => matches!(evidence, Evidence::MultiKill(_)),
            _ => true,
        }));
        let plans = plans(&notes);
        assert_eq!(plans.len(), 1, "{plans:?}");
        assert_eq!(plans[0].1.label, HighlightLabel::Kills { count: 3 });
        assert_eq!(plans[0].1.marks().len(), 3);
        assert_eq!(plans[0].1.end, secs(11.0) + WAIT);
    }

    /// The kill feed of [`two_kills`] at a frame of `frame`: a canvas at the size of the place
    /// of Valorant, then each strip of the place in the gray `strip(t)` (BGRA). Feeds the
    /// samples at `times` to `worker` with the frame size and gives each note with its time.
    fn feed_at(
        worker: &mut Worker,
        frame: (u32, u32),
        samples: &[f64],
        picture: impl Fn(f64, (u32, u32)) -> Canvas,
        strip: impl Fn(f64) -> u8,
    ) -> Vec<(f64, Note)> {
        let place = detector_for("VALORANT")
            .unwrap()
            .place(frame.0, frame.1)
            .unwrap();
        let part = place.parts()[0];
        let now = Instant::now();
        let mut out = Vec::new();
        for &t in samples {
            let canvas = picture(t, (part.width, part.height));
            let strips: Vec<(Vec<u8>, u32, u32)> = place
                .strips()
                .iter()
                .map(|r| {
                    let v = strip(t);
                    (
                        [v, v, v, 255].repeat((r.width * r.height) as usize),
                        r.width,
                        r.height,
                    )
                })
                .collect();
            let mut pictures = vec![canvas.picture(secs(t))];
            pictures.extend(strips.iter().map(|(bgra, w, h)| FeedPicture {
                bgra,
                width: *w,
                height: *h,
                stride: *w as usize * 4,
                at: secs(t),
            }));
            let mut notes = Vec::new();
            worker.picture(&pictures, Some(frame), now, &mut notes);
            out.extend(notes.into_iter().map(|n| (t, n)));
        }
        out
    }

    /// [`two_kills`] in a canvas of `size`.
    fn two_kills_at(at: f64, (w, h): (u32, u32)) -> Canvas {
        let mut canvas = Canvas::new(w, h);
        if (10.0..15.0).contains(&at) {
            canvas.kill_row(0);
        }
        if (19.0..24.0).contains(&at) {
            canvas.kill_row(1);
        }
        canvas
    }

    /// The place of the first `Region` note and the count of its pictures.
    fn region(notes: &[(f64, Note)]) -> (Option<Place>, usize) {
        notes
            .iter()
            .find_map(|(_, n)| match n {
                Note::Region { place, sizes, .. } => Some((*place, sizes.len())),
                _ => None,
            })
            .unwrap()
    }

    /// WP-AC21: a 4:3 frame (1440x1080) gives the place `fill` and the 2 strips in its
    /// `Region` note, and the kill feed at that place gives the highlights and the plans of a
    /// 16:9 frame (1920x1080). The bar tests do not fire.
    #[test]
    fn a_4_by_3_frame_gives_the_place_fill_and_the_highlights_of_16_by_9() {
        let run = |frame| {
            let mut worker = watching(kill_on());
            feed_at(&mut worker, frame, &times(0.0, 30.0), two_kills_at, |_| 100)
        };
        let wide = run((1920, 1080));
        let fill = run((1440, 1080));
        let (place, pictures) = region(&wide);
        assert_eq!((place.unwrap().shape.place, pictures), ("16:9", 1));
        let (place, pictures) = region(&fill);
        assert_eq!((place.unwrap().shape.place, pictures), ("fill", 3));
        assert_eq!(highlights(&fill).len(), 2);
        assert_eq!(highlights(&wide), highlights(&fill));
        assert_eq!(plans(&fill).len(), 2);
        assert_eq!(plans(&wide), plans(&fill));
        assert!(!fill.iter().any(|(_, n)| matches!(n, Note::Bars { .. })));
    }

    /// WP-AC21: black strips above and below while the kill feed moves (a 16:9 picture in a
    /// 4:3 frame, the setting `Letterbox`) give `Note::Bars` after 10 s: the state is then
    /// `Lost` with `black_bars`.
    #[test]
    fn black_strips_above_and_below_give_the_note_of_the_black_bars() {
        let moving = |t: f64, (w, h): (u32, u32)| {
            let mut canvas = Canvas::new(w, h);
            let seed = (t * 2.0) as u32;
            for y in (0..252).step_by(6) {
                for x in (0..410).step_by(6) {
                    let v = ((x as u32 * 31 + y as u32 * 17 + seed * 101) % 200) as u8 + 30;
                    canvas.fill(x, y, x + 6, y + 6, [v, v, v]);
                }
            }
            canvas
        };
        let mut worker = watching(kill_on());
        let notes = feed_at(&mut worker, (1440, 1080), &times(0.0, 15.0), moving, |_| 0);
        let bars: Vec<(f64, bool)> = notes
            .iter()
            .filter_map(|(t, n)| match n {
                Note::Bars { bars, .. } => Some((*t, *bars)),
                _ => None,
            })
            .collect();
        assert_eq!(bars, [(9.5, true)]);
        // The same pictures with strips that are not black: no note.
        let mut worker = watching(kill_on());
        let notes = feed_at(&mut worker, (1440, 1080), &times(0.0, 15.0), moving, |_| 60);
        assert!(!notes.iter().any(|(_, n)| matches!(n, Note::Bars { .. })));
    }

    /// WP-AC19, test 14: a line in a view gives its stopped note (log only) and no highlight
    /// and no plan.
    #[test]
    fn a_stopped_sign_gives_its_note_and_no_plan() {
        let mut worker = watching_overwatch();
        let notes = feed_overwatch(&mut worker, 0.0, 20.0, |t| {
            let level = if (10.0..11.0).contains(&t) { 2 } else { 0 };
            (level, (9.0..12.0).contains(&t))
        });
        let stopped: Vec<(StopKind, u8)> = notes
            .iter()
            .filter_map(|(_, n)| match n {
                Note::LogOnly(LogOnly::Stopped(s)) => Some((s.kind, s.level)),
                _ => None,
            })
            .collect();
        assert_eq!(stopped, [(StopKind::MultiKillInView, 2)]);
        assert!(highlights(&notes).is_empty());
        assert!(plans(&notes).is_empty());
        assert!(!notes.iter().any(|(_, n)| matches!(n, Note::Bars { .. })));
    }

    /// The window of the game is gone while fn8 records the monitor (the game closes): the
    /// main loop gives the work `Sleep` before the flush of the stop, because the last
    /// pictures showed the desktop. Then the open group gives no plan. A flush alone gives
    /// the plan.
    #[test]
    fn the_work_sleep_before_a_flush_gives_no_plan_for_the_open_group() {
        let line = |t: f64| (if (10.0..11.0).contains(&t) { 2 } else { 0 }, false);
        let mut worker = watching_overwatch();
        let notes = feed_overwatch(&mut worker, 9.0, 12.0, line);
        assert_eq!(highlights(&notes).len(), 2);
        assert!(plans(&notes).is_empty());
        let (reply, answer) = crossbeam_channel::bounded(1);
        worker.command(Command::Flush(reply), Instant::now(), &mut Vec::new());
        assert_eq!(answer.try_recv().unwrap().len(), 1);

        let mut worker = watching_overwatch();
        feed_overwatch(&mut worker, 9.0, 12.0, line);
        let mut notes = Vec::new();
        worker.command(Command::Work(Work::Sleep), Instant::now(), &mut notes);
        let (reply, answer) = crossbeam_channel::bounded(1);
        worker.command(Command::Flush(reply), Instant::now(), &mut notes);
        assert!(answer.try_recv().unwrap().is_empty());
        assert!(!notes.iter().any(|n| matches!(n, Note::Plan { .. })));
    }

    /// WP-AC19, test 14: a change of the game gives a new detector (the counts of the old one
    /// first), and the totals of Overwatch 2 come at a flush.
    #[test]
    fn a_change_of_the_game_gives_a_new_detector_and_the_totals_come_at_a_flush() {
        let mut worker = watching(kill_on());
        feed(&mut worker, &times(0.0, 12.0), two_kills);
        let mut notes = Vec::new();
        worker.command(
            Command::Game(detector_for("Overwatch")),
            Instant::now(),
            &mut notes,
        );
        assert!(
            matches!(notes.as_slice(), [Note::Totals(Totals::Valorant(t))] if t.samples == 24),
            "{notes:?}"
        );
        assert_eq!(worker.game().map(|g| g.game), Some("Overwatch"));
        // The same game again: the same detector.
        let mut notes = Vec::new();
        worker.command(
            Command::Game(detector_for("overwatch")),
            Instant::now(),
            &mut notes,
        );
        assert!(notes.is_empty());
        let notes = feed_overwatch(&mut worker, 20.0, 25.0, |t| {
            let level = if (20.0..21.0).contains(&t) { 2 } else { 0 };
            (level, false)
        });
        assert_eq!(highlights(&notes).len(), 2);
        let (reply, _answer) = crossbeam_channel::bounded(1);
        let mut notes = Vec::new();
        worker.command(Command::Flush(reply), Instant::now(), &mut notes);
        let [Note::Totals(Totals::Overwatch(t))] = notes.as_slice() else {
            panic!("{notes:?}");
        };
        assert_eq!(
            (t.samples, t.level_samples, t.kills, t.moments),
            (20, 4, 2, 1)
        );
        // No game: no detector work, and no totals.
        let mut notes = Vec::new();
        worker.command(Command::Game(None), Instant::now(), &mut notes);
        assert!(notes.is_empty(), "{notes:?}");
        let notes = feed_overwatch(&mut worker, 30.0, 32.0, |_| (2, false));
        assert!(notes.is_empty(), "{notes:?}");
    }

    /// The BGRA picture of one part of a sample of the test source.
    struct TestPart {
        bgra: Vec<u8>,
        width: u32,
        height: u32,
    }

    /// The part of the kill feed of Valorant.
    fn kill_feed_parts(canvas: &Canvas) -> Arc<Vec<TestPart>> {
        Arc::new(vec![TestPart {
            bgra: canvas.bgra().to_vec(),
            width: canvas.width(),
            height: canvas.height(),
        }])
    }

    /// The 2 parts of Overwatch 2.
    fn overwatch_test_parts(notice: &PartCanvas, band: &PartCanvas) -> Arc<Vec<TestPart>> {
        Arc::new(
            [notice, band]
                .iter()
                .map(|c| TestPart {
                    bgra: c.bgra().to_vec(),
                    width: c.width(),
                    height: c.height(),
                })
                .collect(),
        )
    }

    /// One sample of the test source.
    struct TestImage {
        parts: Arc<Vec<TestPart>>,
        time: Ticks,
    }

    impl RegionImage for TestImage {
        fn pictures(&self, at: Ticks) -> Pictures<'_> {
            let mut out = Pictures::new();
            for part in self.parts.iter() {
                out.push(FeedPicture {
                    bgra: &part.bgra,
                    width: part.width,
                    height: part.height,
                    stride: part.width as usize * 4,
                    at,
                });
            }
            out
        }

        fn time(&self) -> Ticks {
            self.time
        }
    }

    /// A source of samples that a test sends, and that counts the calls and timeouts of `recv`.
    struct TestSource {
        samples: Receiver<Sample<TestImage>>,
        wake_tx: Sender<()>,
        wake_rx: Receiver<()>,
        calls: Arc<Mutex<u32>>,
        timeouts: Arc<Mutex<u32>>,
    }

    impl TestSource {
        fn new(
            samples: Receiver<Sample<TestImage>>,
            calls: Arc<Mutex<u32>>,
        ) -> (Self, Arc<Mutex<u32>>) {
            let (wake_tx, wake_rx) = crossbeam_channel::unbounded();
            let timeouts = Arc::new(Mutex::new(0));
            (
                TestSource {
                    samples,
                    wake_tx,
                    wake_rx,
                    calls,
                    timeouts: Arc::clone(&timeouts),
                },
                timeouts,
            )
        }
    }

    impl Samples for TestSource {
        type Image = TestImage;

        fn recv(&mut self, timeout: Duration) -> Option<Sample<TestImage>> {
            self.recv_wait(Some(timeout))
        }

        fn recv_wait(&mut self, timeout: Option<Duration>) -> Option<Sample<TestImage>> {
            *self.calls.lock().unwrap() += 1;
            if let Ok(sample) = self.samples.try_recv() {
                return Some(sample);
            }
            if self.wake_rx.try_recv().is_ok() {
                return None;
            }
            match timeout {
                Some(dur) => {
                    crossbeam_channel::select! {
                        recv(self.samples) -> msg => msg.ok(),
                        recv(self.wake_rx) -> _ => None,
                        default(dur) => {
                            *self.timeouts.lock().unwrap() += 1;
                            None
                        }
                    }
                }
                None => {
                    crossbeam_channel::select! {
                        recv(self.samples) -> msg => msg.ok(),
                        recv(self.wake_rx) -> _ => None,
                    }
                }
            }
        }

        fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
            let tx = self.wake_tx.clone();
            Some(Arc::new(move || {
                let _ = tx.send(());
            }))
        }
    }

    /// WP-AC7, test 1, the loop of the thread: it reads no sample while it sleeps; a
    /// `Repeat` samples the last picture again with the new time, so a still screen ends a
    /// wait in time; the notes reach the main loop.
    #[test]
    fn the_thread_sleeps_and_a_repeat_ends_a_wait_on_a_still_picture() {
        let (samples_tx, samples) = crossbeam_channel::unbounded();
        let calls = Arc::new(Mutex::new(0));
        let (source, _) = TestSource::new(samples, Arc::clone(&calls));
        let (notes_tx, notes) = crossbeam_channel::unbounded();
        let thread = HighlightThread::start(
            source,
            kill_on(),
            Ticks::from_secs(30),
            Arc::new(move |note| {
                let _ = notes_tx.send(note);
            }),
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            *calls.lock().unwrap(),
            0,
            "a sleeping thread reads no sample"
        );

        thread.send(Command::Game(detector_for("VALORANT")));
        thread.send(Command::Work(Work::Watch));
        // A kill row that stays on a still screen: 1 picture, then only `Repeat` samples.
        let mut still = Canvas::new(410, 252);
        still.kill_row(2);
        samples_tx
            .send(Sample::Picture(TestImage {
                parts: kill_feed_parts(&still),
                time: secs(10.0),
            }))
            .unwrap();
        for t in times(10.5, 16.0) {
            samples_tx.send(Sample::Repeat(secs(t))).unwrap();
        }
        let mut got = Vec::new();
        while let Ok(note) = notes.recv_timeout(Duration::from_secs(5)) {
            let plan = matches!(note, Note::Plan { .. });
            got.push(note);
            if plan {
                break;
            }
        }
        let plan = got
            .iter()
            .find_map(|n| match n {
                Note::Plan { plan, .. } => Some(plan.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no plan: {got:?}"));
        assert_eq!(plan.end, secs(10.0) + WAIT);
        assert_eq!(plan.label, HighlightLabel::Kill);

        // A flush answers at once, also while the thread waits for samples.
        let started = Instant::now();
        assert_eq!(thread.flush(Duration::from_secs(2)), Some(Vec::new()));
        assert!(started.elapsed() < Duration::from_millis(500));
        thread.stop();
    }

    /// The CPU share of the thread for `game` over `seconds` of samples, 1 each `interval`, of
    /// the picture sets of `parts` (each set for 8 samples, in turn), and the count of the
    /// highlights. The share is the larger of the CPU time that Windows counted (at its clock
    /// ticks) and the busy wall time of the work (an upper bound of the CPU time).
    fn thread_cost(
        game: &str,
        parts: &[Arc<Vec<TestPart>>],
        interval: Duration,
        seconds: u64,
    ) -> (f64, usize) {
        let (samples_tx, samples) = crossbeam_channel::bounded(1);
        let calls = Arc::new(Mutex::new(0));
        let (source, _) = TestSource::new(samples, Arc::clone(&calls));
        let (notes_tx, notes) = crossbeam_channel::unbounded();
        let thread = HighlightThread::start(
            source,
            Switches::default(),
            Ticks::from_secs(30),
            Arc::new(move |note| {
                let _ = notes_tx.send(note);
            }),
        )
        .unwrap();
        thread.send(Command::Game(detector_for(game)));
        thread.send(Command::Work(Work::Watch));
        let start = Instant::now();
        let count = (Duration::from_secs(seconds).as_nanos() / interval.as_nanos()) as u64;
        for i in 0..count {
            let due = start + interval * i as u32;
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            samples_tx
                .send(Sample::Picture(TestImage {
                    parts: Arc::clone(&parts[(i / 8) as usize % parts.len()]),
                    time: Ticks(i as i64 * interval.as_nanos() as i64 / 100),
                }))
                .unwrap();
        }
        std::thread::sleep(interval);
        let cost = thread.stop();
        let wall = start.elapsed();
        let used = cost.cpu.max(cost.busy);
        let share = used.as_secs_f64() / wall.as_secs_f64();
        let found = notes
            .try_iter()
            .filter(|n| matches!(n, Note::Highlight { .. }))
            .count();
        println!(
            "{game}: {count} samples in {wall:?}: thread CPU {:?}, busy {:?}; the larger is {:.3}% of one core; {found} highlights",
            cost.cpu,
            cost.busy,
            share * 100.0
        );
        (share, found)
    }

    /// WP-AC7, part 1.7: with 2 pictures of 819x504 each second for 60 s (the kill feed
    /// region at 1440p, with rows that come and go), the CPU time of the thread is 0.5% of one
    /// core or less. Run in a release build: `scripts\low.cmd cargo test -p fn8 --release
    /// --lib -- --ignored cost_`.
    #[test]
    #[ignore = "cost: 60 s of real time, a release build"]
    fn cost_the_thread_uses_half_a_percent_of_one_core_or_less() {
        const LIMIT: f64 = 0.005;
        // 4 pictures with other rows, so the detector does its full work in each sample.
        let parts: Vec<Arc<Vec<TestPart>>> = (0..4u32)
            .map(|i| {
                let mut canvas = Canvas::new(819, 504);
                canvas.other_row(i % 3);
                if i % 2 == 0 {
                    canvas.kill_row(4);
                }
                kill_feed_parts(&canvas)
            })
            .collect();
        let (share, found) = thread_cost("VALORANT", &parts, Duration::from_millis(500), 60);
        assert!(found > 0, "the detector worked");
        assert!(
            share <= LIMIT,
            "the thread used {:.3}% of one core, limit {:.1}%",
            share * 100.0,
            LIMIT * 100.0
        );
    }

    /// WP-AC19, test 23: with the 2 parts of Overwatch 2 at 1440p (564x264 and 719x65), 4
    /// samples each second for 60 s, with a multi-kill line and a death box that come and go,
    /// the CPU time of the thread is 0.5% of one core or less (the limit of Valorant). Run in a
    /// release build: `scripts\low.cmd cargo test -p fn8 --release --lib -- --ignored cost_`.
    #[test]
    #[ignore = "cost: 60 s of real time, a release build"]
    fn cost_the_thread_with_overwatch_uses_half_a_percent_of_one_core_or_less() {
        const LIMIT: f64 = 0.005;
        let parts: Vec<Arc<Vec<TestPart>>> = (0..4u8)
            .map(|i| {
                let mut notice = PartCanvas::notice(564, 264);
                if i % 2 == 0 {
                    notice.draw(&level_line(2 + i));
                } else {
                    notice.draw(&fn8_highlights::synthetic::overwatch::death_box());
                }
                overwatch_test_parts(&notice, &PartCanvas::band(719, 65))
            })
            .collect();
        let (share, found) = thread_cost("Overwatch", &parts, Duration::from_millis(250), 60);
        assert!(found > 0, "the detector worked");
        assert!(
            share <= LIMIT,
            "the thread used {:.3}% of one core, limit {:.1}%",
            share * 100.0,
            LIMIT * 100.0
        );
    }

    /// Finding 6: while watching a game with samples arriving at 2 Hz for 1 s, the worker
    /// sleeps until the next sample with zero timeout wakeups (no 50 ms poll).
    #[test]
    fn active_worker_has_zero_timeout_polls_at_2hz() {
        let (samples_tx, samples) = crossbeam_channel::unbounded();
        let calls = Arc::new(Mutex::new(0));
        let (source, timeouts) = TestSource::new(samples, Arc::clone(&calls));
        let (notes_tx, _notes) = crossbeam_channel::unbounded();
        let thread = HighlightThread::start(
            source,
            kill_on(),
            Ticks::from_secs(30),
            Arc::new(move |note| {
                let _ = notes_tx.send(note);
            }),
        )
        .unwrap();
        thread.send(Command::Game(detector_for("VALORANT")));
        thread.send(Command::Work(Work::Watch));

        let canvas = Canvas::new(410, 252);
        let parts = kill_feed_parts(&canvas);
        for i in 0..3u32 {
            samples_tx
                .send(Sample::Picture(TestImage {
                    parts: Arc::clone(&parts),
                    time: secs(1.0 + f64::from(i) * 0.5),
                }))
                .unwrap();
            if i < 2 {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            *timeouts.lock().unwrap(),
            0,
            "expected zero timeout wakeups during 2 Hz sampling"
        );
        thread.stop();
    }

    /// Finding 6: with a real `TapReceiver` and no incoming samples, `Flush` and `Stop` wake
    /// the sleeping worker immediately with zero lost wakeups.
    #[test]
    fn tap_receiver_wakes_immediately_on_flush_and_stop() {
        use fn8_encode::RegionTap;

        let (_tap, receiver) = RegionTap::with_rects(SAMPLE_INTERVAL, |_, _| None);
        let (notes_tx, _notes) = crossbeam_channel::unbounded();
        let thread = HighlightThread::start(
            TapSource::new(receiver, Arc::new(FrameSize::default())),
            kill_on(),
            Ticks::from_secs(30),
            Arc::new(move |note| {
                let _ = notes_tx.send(note);
            }),
        )
        .unwrap();
        thread.send(Command::Game(detector_for("VALORANT")));
        thread.send(Command::Work(Work::Watch));
        // Let the worker enter the indefinite `TapReceiver::recv_wait(None)` sleep.
        std::thread::sleep(Duration::from_millis(40));

        // Repeat Flush several times back-to-back to catch any lost-wakeup race.
        for _ in 0..5 {
            let started = Instant::now();
            assert_eq!(thread.flush(Duration::from_millis(500)), Some(Vec::new()));
            assert!(
                started.elapsed() < Duration::from_millis(100),
                "Flush waited {:?}",
                started.elapsed()
            );
        }

        // Stop must also wake immediately from the sleeping wait.
        std::thread::sleep(Duration::from_millis(20));
        let started = Instant::now();
        thread.stop();
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "Stop waited {:?}",
            started.elapsed()
        );
    }
}
