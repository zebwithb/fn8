//! GPU tests for the region tap of the video pipeline (WP-AC9, and 2 rectangles of one frame and
//! a change while the tap lives: WP-AC19). They use the synthetic source and the real encoder:
//! no window and no screen capture. The GPU work of the tap is the plain copy of
//! `fn8_capture::RegionReader`, one reader for each rectangle. Run them with
//! `cargo test -p fn8-encode --test gpu_tap -- --ignored --nocapture`.
#![cfg(windows)]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use fn8_capture::{GpuDevice, Rect, SyntheticMode};
use fn8_encode::{
    EncoderFamily, EncoderSettings, PipelineStats, RateControl, RegionTap, TapReceiver, TapRects,
    TapSample, VideoPipeline,
};
use fn8_types::Ticks;
use fn8_types::budget::OutputFormat;
use fn8_types::media::{Packet, PacketSink};

/// One GPU test at a time, also when the test runner starts them on several threads: the
/// cost test compares times.
static GPU: Mutex<()> = Mutex::new(());

fn gpu_lock() -> MutexGuard<'static, ()> {
    GPU.lock().unwrap_or_else(|p| p.into_inner())
}

const HALF_SECOND: Ticks = Ticks(Ticks::PER_SECOND / 2);

/// The kill feed region at 1080p and at 1440p (`docs/workplan/WP-AC9.md`).
const FEED_1080: Rect = rect(1305, 75, 614, 378);
const FEED_1440: Rect = rect(1740, 100, 819, 504);

const fn rect(left: u32, top: u32, width: u32, height: u32) -> Rect {
    Rect {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

/// A sink that keeps the pts and the time of each packet.
#[derive(Default)]
struct TimesSink(Mutex<Vec<(i64, Ticks)>>);

impl PacketSink for TimesSink {
    fn push(&self, packet: Packet) {
        self.0.lock().unwrap().push((packet.pts, packet.time));
    }
}

impl TimesSink {
    /// The pts of each packet time.
    fn pts_by_time(&self) -> HashMap<Ticks, i64> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|&(p, t)| (t, p))
            .collect()
    }
}

fn settings(device: &GpuDevice, width: u32, height: u32, bitrate: u32) -> EncoderSettings {
    let family = EncoderFamily::for_vendor(device.vendor_id()).expect("an NVIDIA or AMD GPU");
    let output = OutputFormat {
        width,
        height,
        fps: 60,
        below_quality_floor: false,
    };
    EncoderSettings::new(family, output, RateControl::Bitrate(bitrate))
}

/// A tap that reads `area` of frames of `width` x `height`, and no rectangle of other sizes.
fn tap_for(width: u32, height: u32, area: Rect) -> (RegionTap, TapReceiver) {
    RegionTap::new(HALF_SECOND, move |w, h| {
        ((w, h) == (width, height)).then_some(area)
    })
}

fn start(
    device: &GpuDevice,
    size: (u32, u32),
    sink: Arc<TimesSink>,
    tap: Option<&RegionTap>,
) -> VideoPipeline {
    let settings = settings(device, size.0, size.1, 8_000_000);
    match tap {
        Some(tap) => VideoPipeline::start_synthetic_with_tap(
            device,
            size.0,
            size.1,
            SyntheticMode::Pattern,
            &settings,
            sink,
            tap,
        ),
        None => VideoPipeline::start_synthetic(
            device,
            size.0,
            size.1,
            SyntheticMode::Pattern,
            &settings,
            sink,
        ),
    }
    .unwrap()
}

/// Gives each sample that comes in `duration` to `f`.
fn receive(rx: &TapReceiver, duration: Duration, mut f: impl FnMut(TapSample)) {
    let deadline = Instant::now() + duration;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        if let Some(sample) = rx.recv_timeout(left) {
            f(sample);
        }
    }
}

fn drain(rx: &TapReceiver) {
    while rx.try_recv().is_some() {}
}

/// The time from now to the first picture, at most `limit`. Panics on another sample.
fn first_picture(rx: &TapReceiver, limit: Duration) -> Duration {
    let started = Instant::now();
    match rx.recv_timeout(limit) {
        Some(TapSample::Picture(_)) => started.elapsed(),
        other => panic!("expected a picture in {limit:?}, got {other:?}"),
    }
}

/// Test 3: 10 s at 1920x1080 and 60 frames each second: 19 to 21 pictures of 614x378, the
/// times rise, and each time is the time of a packet.
#[test]
#[ignore = "GPU"]
fn gpu_tap_rate_size_time() {
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    println!("adapter: {}", device.adapter_name());
    let (tap, rx) = tap_for(1920, 1080, FEED_1080);
    tap.set_on(true);
    let sink = Arc::new(TimesSink::default());
    let pipeline = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    let mut pictures = Vec::new();
    let mut others = Vec::new();
    let mut take = |sample: TapSample| match sample {
        TapSample::Picture(p) => pictures.push((p.width, p.height, p.stride, p.time)),
        other => others.push(format!("{other:?}")),
    };
    receive(&rx, Duration::from_secs(10), &mut take);
    let stats = pipeline.stop().unwrap();
    while let Some(sample) = rx.try_recv() {
        take(sample);
    }
    let tap_stats = tap.stats();
    println!("pipeline: {stats:?}");
    println!("tap: {tap_stats:?}");
    println!("{} pictures", pictures.len());

    assert!(others.is_empty(), "other samples: {others:?}");
    assert!(
        (19..=21).contains(&pictures.len()),
        "{} pictures in 10 s",
        pictures.len()
    );
    assert_eq!(tap_stats.pictures, pictures.len() as u64);
    assert_eq!(tap_stats.errors, 0);
    let packet_times: HashSet<Ticks> = sink.pts_by_time().into_keys().collect();
    for (width, height, stride, time) in &pictures {
        assert_eq!((*width, *height), (614, 378));
        assert!(*stride >= 614 * 4);
        assert!(
            packet_times.contains(time),
            "no packet has the time {time:?}"
        );
    }
    for pair in pictures.windows(2) {
        let gap = pair[1].3 - pair[0].3;
        assert!(gap >= HALF_SECOND, "pictures {gap:?} apart");
    }
}

/// The bytes of pixel (x, y) of frame `frame` of `SyntheticMode::Pattern` at `w` x `h` (the
/// drawing of `fn8_capture::SyntheticSource`), with the background value `bg`.
fn pattern_pixel(frame: u64, x: u32, y: u32, w: u32, h: u32, bg: u8) -> [u8; 4] {
    const BARS: [[f32; 3]; 8] = [
        [0.75, 0.75, 0.75],
        [0.75, 0.75, 0.0],
        [0.0, 0.75, 0.75],
        [0.0, 0.75, 0.0],
        [0.75, 0.0, 0.75],
        [0.75, 0.0, 0.0],
        [0.0, 0.0, 0.75],
        [0.0, 0.0, 0.0],
    ];
    const WHITE: [u8; 4] = [255; 4];
    let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
    let block = w / 32;
    if y >= h - h / 20 {
        for bit in 0..16 {
            let left = bit * block * 2;
            if frame >> bit & 1 == 1 && x >= left && x < left + block {
                return WHITE;
            }
        }
    }
    let square = h / 6;
    let travel = (w - square).max(1) as u64;
    let sx = ((frame * 8) % travel) as i32;
    let sy = h * 7 / 10 - square / 2;
    if x >= sx && x < sx + square && y >= sy && y < sy + square {
        return WHITE;
    }
    if y < h * 6 / 10 {
        let bar = (0..8)
            .find(|&i| x >= w * i / 8 && x < w * (i + 1) / 8)
            .unwrap();
        let unorm = |c: f32| (c * 255.0).round() as u8;
        let [r, g, b] = BARS[bar as usize];
        return [unorm(b), unorm(g), unorm(r), 255];
    }
    [bg, bg, bg, 255]
}

/// Test 4: a picture equals the same rectangle of the frame that its packet shows, byte for
/// byte. The rectangle holds the bottom of the bars, the moving square and bits 0 to 7 of
/// the frame counter of `SyntheticMode::Pattern`, so each frame has other pixels.
#[test]
#[ignore = "GPU"]
fn gpu_tap_exact_pixels() {
    const AREA: Rect = rect(0, 600, 960, 480);
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    let (tap, rx) = tap_for(1920, 1080, AREA);
    tap.set_on(true);
    let sink = Arc::new(TimesSink::default());
    let pipeline = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    let mut pictures = Vec::new();
    receive(&rx, Duration::from_secs(3), |sample| {
        if let TapSample::Picture(p) = sample {
            pictures.push((p.time, p.stride, p.bgra.clone()));
        }
    });
    let stats = pipeline.stop().unwrap();
    let pts_by_time = sink.pts_by_time();
    println!("pipeline: {stats:?}");
    assert!(pictures.len() >= 5, "{} pictures in 3 s", pictures.len());

    let (w, h) = (1920, 1080);
    for (time, stride, bgra) in &pictures {
        let pixel = |x: u32, y: u32| {
            let at = (y - AREA.top) as usize * stride + (x - AREA.left) as usize * 4;
            [bgra[at], bgra[at + 1], bgra[at + 2], bgra[at + 3]]
        };
        // 0.1 as UNORM8 is 25.5: the GPU rounds it to 25 or 26.
        let background = pixel(0, 1000);
        let bg = background[0];
        assert!(
            (bg == 25 || bg == 26) && background == [bg, bg, bg, 255],
            "background {background:?}"
        );
        // Bits 0 to 7 of the frame counter.
        let low = (0..8u64)
            .filter(|&bit| pixel(bit as u32 * 120 + 30, 1050) == [255; 4])
            .fold(0u64, |n, bit| n | 1 << bit);
        let pts = *pts_by_time
            .get(time)
            .unwrap_or_else(|| panic!("no packet has the time {time:?}")) as u64;
        // pts = frame + ticks missed before it.
        let frame = pts - (pts + 256 - low) % 256;
        assert!(
            pts - frame <= stats.ticks_missed,
            "packet {pts} shows frame {frame}, {} ticks missed",
            stats.ticks_missed
        );
        let row = AREA.width() as usize * 4;
        for y in AREA.top..AREA.bottom {
            let start = (y - AREA.top) as usize * stride;
            let want: Vec<u8> = (AREA.left..AREA.right)
                .flat_map(|x| pattern_pixel(frame, x, y, w, h, bg))
                .collect();
            assert!(
                bgra[start..start + row] == want[..],
                "frame {frame} (packet {pts}): row {y} differs"
            );
        }
        println!(
            "packet {pts}: frame {frame}, {row} bytes x {} rows equal",
            AREA.height()
        );
    }
}

/// The 2 parts of Overwatch 2 at 1080p (`fn8_highlights`: the notice part and the band part).
const NOTICE_1080: Rect = rect(749, 729, 422, 198);
const BAND_1080: Rect = rect(1267, 108, 540, 49);
const QUARTER_SECOND: Ticks = Ticks(Ticks::PER_SECOND / 4);

/// The frame of `SyntheticMode::Pattern` that each picture of a sample shows: the frame of the
/// packet with the time of the sample, minus up to `missed` ticks. `None` when no such frame
/// gives each picture byte for byte.
fn frame_of(
    pictures: &[(Rect, usize, Vec<u8>)],
    pts: u64,
    missed: u64,
    (w, h): (u32, u32),
) -> Option<u64> {
    (0..=missed.min(pts)).map(|k| pts - k).find(|&frame| {
        [25u8, 26].iter().any(|&bg| {
            pictures.iter().all(|(area, stride, bgra)| {
                let row = area.width() as usize * 4;
                (area.top..area.bottom).all(|y| {
                    let start = (y - area.top) as usize * stride;
                    let want: Vec<u8> = (area.left..area.right)
                        .flat_map(|x| pattern_pixel(frame, x, y, w, h, bg))
                        .collect();
                    bgra[start..start + row] == want[..]
                })
            })
        })
    })
}

/// WP-AC19, tests 12 and 13: a tap of 2 rectangles at 0.25 s gives 1 sample in each interval,
/// with 1 picture of each rectangle, of one frame, with 1 time; the pixels of each picture are
/// the pixels of its rectangle in the frame of its packet.
#[test]
#[ignore = "GPU"]
fn gpu_tap_two_rectangles_of_one_frame() {
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    let (tap, rx) = RegionTap::with_rects(QUARTER_SECOND, |w, h| {
        ((w, h) == (1920, 1080)).then(|| TapRects::new(&[NOTICE_1080, BAND_1080]).unwrap())
    });
    tap.set_on(true);
    let sink = Arc::new(TimesSink::default());
    let pipeline = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    let mut samples = Vec::new();
    let mut others = Vec::new();
    receive(&rx, Duration::from_secs(4), |sample| match sample {
        TapSample::Picture(p) => samples.push(
            p.pictures()
                .iter()
                .map(|q| (q.width, q.height, q.stride, q.time, q.bgra.clone()))
                .collect::<Vec<_>>(),
        ),
        other => others.push(format!("{other:?}")),
    });
    let stats = pipeline.stop().unwrap();
    let tap_stats = tap.stats();
    println!("pipeline: {stats:?}");
    println!("tap: {tap_stats:?}");
    assert!(others.is_empty(), "other samples: {others:?}");
    assert!(
        (15..=17).contains(&samples.len()),
        "{} samples in 4 s",
        samples.len()
    );
    assert_eq!(tap_stats.errors, 0);
    assert_eq!(tap_stats.copies, 2 * tap_stats.pictures);
    let pts_by_time = sink.pts_by_time();
    let mut times = Vec::new();
    for sample in &samples {
        assert_eq!(sample.len(), 2);
        assert_eq!((sample[0].0, sample[0].1), (422, 198));
        assert_eq!((sample[1].0, sample[1].1), (540, 49));
        let time = sample[0].3;
        assert_eq!(sample[1].3, time, "2 times in one sample");
        let pts = *pts_by_time
            .get(&time)
            .unwrap_or_else(|| panic!("no packet has the time {time:?}")) as u64;
        let pictures: Vec<(Rect, usize, Vec<u8>)> = [NOTICE_1080, BAND_1080]
            .iter()
            .zip(sample)
            .map(|(area, p)| (*area, p.2, p.4.clone()))
            .collect();
        let frame = frame_of(&pictures, pts, stats.ticks_missed, (1920, 1080));
        assert!(
            frame.is_some(),
            "packet {pts}: the pictures are not of one frame"
        );
        times.push(time);
    }
    for pair in times.windows(2) {
        assert!(
            pair[1] - pair[0] >= QUARTER_SECOND,
            "samples {pair:?} too close"
        );
    }
    println!(
        "{} samples of 2 rectangles, each of one frame, byte for byte",
        samples.len()
    );
}

/// WP-AC19, test 12: a change of the rectangles and of the interval while the tap is on. The
/// pipeline keeps running; the samples after the change have the new rectangles at the new
/// interval, and no `Repeat` comes before the first picture of the new rectangles.
#[test]
#[ignore = "GPU"]
fn gpu_tap_change_of_the_rectangles_while_on() {
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    let (tap, rx) = tap_for(1920, 1080, FEED_1080);
    tap.set_on(true);
    let sink = Arc::new(TimesSink::default());
    let pipeline = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    let mut before = 0;
    receive(&rx, Duration::from_secs(2), |sample| {
        if let TapSample::Picture(p) = sample {
            assert_eq!(p.pictures().len(), 1);
            before += 1;
        }
    });
    let changed = Instant::now();
    tap.set_rects(QUARTER_SECOND, |w, h| {
        ((w, h) == (1920, 1080)).then(|| TapRects::new(&[NOTICE_1080, BAND_1080]).unwrap())
    });
    // (seconds after the change, kind, count of pictures, time)
    let mut after = Vec::new();
    receive(&rx, Duration::from_secs(3), |sample| {
        let at = changed.elapsed().as_secs_f64();
        match sample {
            TapSample::Picture(p) => after.push((at, "picture", p.pictures().len(), p.time)),
            TapSample::Repeat { time } => after.push((at, "repeat", 0, time)),
            TapSample::NoRegion { time, .. } => after.push((at, "no region", 0, time)),
        }
    });
    let stats = pipeline.stop().unwrap();
    println!("pipeline: {stats:?}");
    println!("tap: {:?}", tap.stats());
    println!("{before} samples of 1 rectangle at 0.5 s before the change");
    let first = after
        .iter()
        .position(|s| s.1 == "picture" && s.2 == 2)
        .unwrap_or_else(|| panic!("no picture of the new rectangles: {after:?}"));
    println!(
        "the first picture of the 2 rectangles came {:.3} s after the change; {} samples in 3 s",
        after[first].0,
        after.len()
    );
    assert!((3..=5).contains(&before), "{before} samples in 2 s");
    // At most 1 sample of the old rectangle that was handed over before the change, and no
    // repeat before the first picture of the new rectangles.
    assert!(first <= 1, "{after:?}");
    assert!(
        after[..first].iter().all(|s| s.1 == "picture" && s.2 == 1),
        "{after:?}"
    );
    assert!(after[first].0 < 0.5, "{after:?}");
    let new = &after[first..];
    assert!(
        new.iter().all(|s| s.1 == "picture" && s.2 == 2),
        "{after:?}"
    );
    assert!(
        (10..=13).contains(&new.len()),
        "{} samples in 3 s: {after:?}",
        new.len()
    );
    for pair in new.windows(2) {
        assert!(pair[1].3 - pair[0].3 >= QUARTER_SECOND, "{pair:?}");
    }
    assert_eq!(tap.stats().errors, 0);
}

/// Test 5: off gives no sample, on again gives a picture in 1 s or less, a second pipeline
/// gives its pictures to the same receiver, and a size with no rectangle gives 1 `NoRegion`
/// and no copy.
#[test]
#[ignore = "GPU"]
fn gpu_tap_on_off_and_new_pipelines() {
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    let (tap, rx) = tap_for(1920, 1080, FEED_1080);
    let sink = Arc::new(TimesSink::default());

    // Off at the start: no sample.
    let first = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_none());
    assert_eq!(tap.stats().copies, 0);
    tap.set_on(true);
    let to_first = first_picture(&rx, Duration::from_secs(1));

    tap.set_on(false);
    // A sample that the video thread handed over before it saw the switch.
    std::thread::sleep(Duration::from_millis(100));
    drain(&rx);
    let before = tap.stats();
    let off = rx.recv_timeout(Duration::from_secs(3));
    assert!(off.is_none(), "off gave {off:?}");
    assert_eq!(tap.stats().copies, before.copies, "off made a copy");

    tap.set_on(true);
    let to_on = first_picture(&rx, Duration::from_secs(1));
    first.stop().unwrap();
    drain(&rx);

    let second = start(&device, (1920, 1080), Arc::clone(&sink), Some(&tap));
    let to_second = first_picture(&rx, Duration::from_secs(1));
    second.stop().unwrap();
    drain(&rx);

    let before = tap.stats();
    let third = start(&device, (1280, 720), Arc::clone(&sink), Some(&tap));
    let mut samples = Vec::new();
    receive(&rx, Duration::from_secs(2), |sample| {
        samples.push(format!("{sample:?}"))
    });
    third.stop().unwrap();
    let after = tap.stats();
    println!(
        "first picture: {to_first:?} after on, {to_on:?} after on again, {to_second:?} in the second pipeline"
    );
    println!("tap: {after:?}");
    println!("1280x720 samples: {samples:?}");
    assert_eq!(samples.len(), 1, "{samples:?}");
    assert!(
        samples[0].starts_with("NoRegion { width: 1280, height: 720"),
        "{samples:?}"
    );
    assert_eq!(
        after.copies, before.copies,
        "a size with no rectangle made a copy"
    );
    assert_eq!(after.no_regions, before.no_regions + 1);
    assert_eq!(after.errors, 0);
}

/// The sums of several runs of one kind (no tap, or tap on).
#[derive(Default)]
struct Totals {
    seconds: u64,
    outputs: u64,
    encode_nanos: u128,
    ticks_missed: u64,
    pictures: u64,
}

impl Totals {
    fn add(&mut self, seconds: u64, stats: &PipelineStats, pictures: u64) {
        let outputs = stats.frames_encoded + stats.frames_repeated;
        self.seconds += seconds;
        self.outputs += outputs;
        self.encode_nanos += stats.encode_time_mean.as_nanos() * u128::from(outputs);
        self.ticks_missed += stats.ticks_missed;
        self.pictures += pictures;
    }

    /// The mean encode time of all output frames, ms.
    fn mean_ms(&self) -> f64 {
        self.encode_nanos as f64 / self.outputs as f64 / 1e6
    }
}

/// `seconds` of the synthetic source at 2560x1440 and 60 frames each second, with or without
/// the tap. A receiver thread takes the pictures, as the recorder does.
fn cost_run(
    device: &GpuDevice,
    seconds: u64,
    tap: Option<(&RegionTap, &TapReceiver)>,
) -> (PipelineStats, u64) {
    let sink = Arc::new(TimesSink::default());
    let settings = settings(device, 2560, 1440, 12_000_000);
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let receiver = tap.map(|(_, rx)| {
            let done = &done;
            scope.spawn(move || {
                let mut pictures = 0u64;
                while !done.load(Ordering::Relaxed) {
                    if let Some(TapSample::Picture(_)) = rx.recv_timeout(Duration::from_millis(100))
                    {
                        pictures += 1;
                    }
                }
                pictures
            })
        });
        let pipeline = match tap {
            Some((tap, _)) => VideoPipeline::start_synthetic_with_tap(
                device,
                2560,
                1440,
                SyntheticMode::Pattern,
                &settings,
                sink,
                tap,
            ),
            None => VideoPipeline::start_synthetic(
                device,
                2560,
                1440,
                SyntheticMode::Pattern,
                &settings,
                sink,
            ),
        }
        .unwrap();
        std::thread::sleep(Duration::from_secs(seconds));
        let stats = pipeline.stop().unwrap();
        done.store(true, Ordering::Relaxed);
        let pictures = receiver.map_or(0, |r| r.join().unwrap());
        (stats, pictures)
    })
}

/// Test 6: the cost on the video thread. 60 s at 2560x1440 with the rectangle 819x504 with no
/// tap, and 60 s with the tap on. A synthetic frame is easy to compress: this is a proxy for
/// a game.
///
/// The 60 s of each kind are 6 runs of 10 s, in the order no tap, tap, tap, no tap, ... (each
/// pair in the other order than the pair before it), after a run of 10 s that is not counted.
/// Two single runs of 60 s, one after the other, differed in the mean encode time by +0.9%
/// (before the tap moved ahead of the blit), -11.3% and +8.6% (on this PC with other programs
/// at work). The interleaved method gave +5.4% and -5.2% (2 measurements), with pairs of 10 s
/// from -15.5% to +4.7%: the noise of this number is larger than the 5% limit of the brief,
/// so the test cannot check that limit. It prints the difference and does not fail on it
/// (decision of the integrator at the review, 2026-12-07: the limit is not verified). The
/// limits that the test enforces are the times of the tap calls on the video thread and the
/// missed ticks. The FPS cost in a game is the test of the recorder package (`fn8-bench`).
#[test]
#[ignore = "GPU"]
fn gpu_tap_cost_on_the_video_thread() {
    const SECONDS: u64 = 10;
    let _gpu = gpu_lock();
    let device = GpuDevice::new_high_performance().unwrap();
    println!("adapter: {}", device.adapter_name());
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let (warm_up, _) = cost_run(&device, SECONDS, None);
    println!("warm-up (not counted): {warm_up:?}");

    let (tap, rx) = tap_for(2560, 1440, FEED_1440);
    tap.set_on(true);
    let mut without = Totals::default();
    let mut with = Totals::default();
    let mut pairs = Vec::new();
    for pair in 0..6 {
        let order = if pair % 2 == 0 {
            [false, true]
        } else {
            [true, false]
        };
        let mut means = [0.0; 2];
        for tapped in order {
            let (stats, pictures) = cost_run(&device, SECONDS, tapped.then_some((&tap, &rx)));
            println!(
                "{}: mean encode {:.4} ms, ticks missed {}, pictures {pictures}",
                if tapped { "tap on" } else { "no tap" },
                ms(stats.encode_time_mean),
                stats.ticks_missed
            );
            means[usize::from(tapped)] = ms(stats.encode_time_mean);
            let totals = if tapped { &mut with } else { &mut without };
            totals.add(SECONDS, &stats, pictures);
        }
        pairs.push(format!("{:+.1}%", (means[1] - means[0]) / means[0] * 100.0));
    }
    println!("tap against no tap in each pair: {}", pairs.join(", "));
    let tap_stats = tap.stats();
    let difference = (with.mean_ms() - without.mean_ms()) / without.mean_ms() * 100.0;
    println!("tap: {tap_stats:?}");
    println!(
        "longest copy call {:.3} ms (the first copy of each pipeline, which makes the staging \
         texture: {:.3} ms), longest read call {:.3} ms",
        ms(tap_stats.copy_time_max),
        ms(tap_stats.first_copy_time_max),
        ms(tap_stats.read_time_max)
    );
    println!(
        "ticks missed in {} s: {} with no tap, {} with the tap",
        with.seconds, without.ticks_missed, with.ticks_missed
    );
    println!(
        "mean encode time: {:.4} ms with no tap ({} frames), {:.4} ms with the tap ({} frames): {difference:+.2}%",
        without.mean_ms(),
        without.outputs,
        with.mean_ms(),
        with.outputs
    );
    println!("pictures received: {}", with.pictures);

    assert!(
        (115..=127).contains(&with.pictures),
        "{} pictures in 60 s",
        with.pictures
    );
    assert_eq!(tap_stats.errors, 0);
    assert!(
        tap_stats.copy_time_max <= Duration::from_millis(2),
        "longest copy call {:.3} ms > 2 ms",
        ms(tap_stats.copy_time_max)
    );
    assert!(
        tap_stats.first_copy_time_max <= Duration::from_millis(2),
        "the first copy (it makes the staging texture) took {:.3} ms > 2 ms",
        ms(tap_stats.first_copy_time_max)
    );
    assert!(
        tap_stats.read_time_max <= Duration::from_millis(4),
        "longest read call {:.3} ms > 4 ms",
        ms(tap_stats.read_time_max)
    );
    assert!(
        with.ticks_missed <= without.ticks_missed + 2,
        "ticks missed: {} with the tap, {} with no tap",
        with.ticks_missed,
        without.ticks_missed
    );
    // The mean encode time is printed above and is not a limit: see the doc comment.
}
