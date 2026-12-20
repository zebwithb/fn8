//! The acceptance tests of WP-GP1 that need no GPU (`docs/workplan/WP-GP1.md`).

use std::collections::hash_map::DefaultHasher;
use std::ffi::c_int;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Render, RenderImage, TestAppContext,
    VisualTestContext, Window,
};
use rsmpeg::avutil::AVFrame;
use rsmpeg::ffi;

use crate::clock::manual::ManualTime;
use crate::clock::{Monotonic, TimeSource};
use crate::media::{Scaler, VideoDecoder, open_input};
use crate::picture;
use crate::sound::SoundFormat;
use crate::sound::fake::{FakeOutput, Log, MarkSource};
use crate::testclip::{self, ClipSpec, TestCodec};
use crate::{Playback, Player, probe, video};

/// The folder of the test clips (gitignored).
fn clip_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scratch/gpui")
}

/// The clip of `spec`, made once for each test run.
fn clip(spec: ClipSpec) -> PathBuf {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    testclip::clip(&clip_dir(), &spec)
}

/// A small 60 fps clip of `seconds`.
fn small(codec: TestCodec, seconds: u32) -> PathBuf {
    clip(ClipSpec {
        width: 320,
        height: 180,
        fps: 60,
        seconds,
        codec,
        bitrate: 600_000,
    })
}

/// The 1600 x 900, 60 fps, 30 s H.264 clip of the decode pace test.
fn clip_900p_h264() -> PathBuf {
    clip(ClipSpec {
        width: 1600,
        height: 900,
        fps: 60,
        seconds: 30,
        codec: TestCodec::H264,
        bitrate: 6_000_000,
    })
}

const FRAME: f64 = 1.0 / 60.0;

/// Each frame of `path` decoded in order: its time and a hash of its BGRA pixels at `out`.
fn reference(path: &Path, out: (u32, u32)) -> Vec<(f64, u64)> {
    let mut dec = VideoDecoder::open(path).unwrap();
    let mut scaler = Scaler::new();
    let mut pixels = picture::new_pixels(out.0, out.1);
    let mut frames = Vec::new();
    while let Some(mut frame) = dec.next().unwrap() {
        scaler.scale(&mut frame, out.0, out.1, &mut pixels).unwrap();
        frames.push((dec.seconds(dec.pts(&frame)), hash(&pixels)));
    }
    frames
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// The hash of the pixels of a GPUI image, to compare with [`reference`].
fn image_hash(image: &RenderImage) -> u64 {
    hash(image.as_bytes(0).unwrap())
}

/// The frame of `path` at clip time `time`, converted by the test itself to plain RGB24
/// (rows of `out.0 * 3` bytes) with a scaler context of its own.
fn plain_rgb(path: &Path, time: f64, out: (u32, u32)) -> Vec<u8> {
    let mut dec = VideoDecoder::open(path).unwrap();
    let mut scaler = Scaler::new();
    let mut scratch = picture::new_pixels(out.0, out.1);
    while let Some(mut frame) = dec.next().unwrap() {
        if (dec.seconds(dec.pts(&frame)) - time).abs() > 1e-6 {
            continue;
        }
        // The scaler of the player fills the colors that the clip leaves open, so that both
        // conversions use the same matrix and range.
        scaler
            .scale(&mut frame, out.0, out.1, &mut scratch)
            .unwrap();
        let mut rgb = AVFrame::new();
        let d = rgb.as_mut_ptr();
        let mut rows = Vec::with_capacity(out.0 as usize * out.1 as usize * 3);
        // SAFETY: `d` is a new frame that only this test owns; FFmpeg allocates its buffer.
        // `ctx` is a new context, freed before the block ends. The rows read stay inside
        // the buffer: `height` rows of `linesize` bytes, each at least `width * 3` bytes.
        unsafe {
            (*d).format = ffi::AV_PIX_FMT_RGB24;
            (*d).width = out.0 as c_int;
            (*d).height = out.1 as c_int;
            (*d).color_range = ffi::AVCOL_RANGE_JPEG;
            (*d).colorspace = ffi::AVCOL_SPC_RGB;
            (*d).color_primaries = frame.color_primaries;
            (*d).color_trc = frame.color_trc;
            assert!(ffi::av_frame_get_buffer(d, 0) >= 0);
            let mut ctx = ffi::sws_alloc_context();
            assert!(!ctx.is_null());
            (*ctx).flags = ffi::SWS_BILINEAR as _;
            let ret = ffi::sws_scale_frame(ctx, d, frame.as_ptr());
            ffi::sws_free_context(&raw mut ctx);
            assert!(ret >= 0, "swscale error {ret}");
            for row in 0..out.1 as usize {
                let start = (*d).data[0].add(row * (*d).linesize[0] as usize);
                rows.extend_from_slice(std::slice::from_raw_parts(start, out.0 as usize * 3));
            }
        }
        return rows;
    }
    panic!("no frame at {time} s");
}

/// WP-GP1F acceptance 2: the picture that the player gives GPUI has the colors and rows of
/// the same frame decoded to plain RGB. Fails on a swap of red and blue or a wrong row.
#[test]
fn the_picture_matches_a_plain_rgb_decode() {
    let path = small(TestCodec::H264, 10);
    let mut p = Playback::open(&path, (320, 180)).unwrap();
    let (w, h) = p.picture_size();
    assert_eq!((w, h), (320, 180));
    p.seek(2.5);
    let image = settle_frame(&mut p);
    let bgra = image.as_bytes(0).unwrap();
    let rgb = plain_rgb(&path, p.image_time().unwrap(), (w, h));
    let mut colored = 0;
    for y in (0..h).step_by(7) {
        for x in (0..w).step_by(13) {
            let i = (y * w + x) as usize;
            let want = &rgb[i * 3..i * 3 + 3];
            let got = [bgra[i * 4 + 2], bgra[i * 4 + 1], bgra[i * 4]];
            for c in 0..3 {
                assert!(
                    got[c].abs_diff(want[c]) <= 2,
                    "channel {c} (0 red, 1 green, 2 blue) at ({x}, {y}): {} in the picture, {} in plain RGB",
                    got[c],
                    want[c]
                );
            }
            if want[0].abs_diff(want[2]) > 8 {
                colored += 1;
            }
        }
    }
    // A swap of red and blue shows only where red and blue differ.
    assert!(
        colored >= 20,
        "only {colored} sampled pixels differ in red and blue"
    );
}

/// The frame of the reference that shows at clip time `t`.
fn frame_at(frames: &[(f64, u64)], t: f64) -> (f64, u64) {
    frames
        .iter()
        .rev()
        .find(|(time, _)| *time <= t + 1e-9)
        .copied()
        .unwrap_or(frames[0])
}

/// A fixed sequence of times in `[0, top)`.
fn times(count: usize, top: f64) -> Vec<f64> {
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    (0..count)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % 1_000_000) as f64 / 1_000_000.0 * top
        })
        .collect()
}

/// Waits for the frame of the last seek and takes it.
fn settle_frame(p: &mut Playback) -> Arc<RenderImage> {
    p.settle();
    p.advance();
    p.image().expect("a picture after the seek")
}

fn check_seeks(codec: TestCodec) {
    let path = small(codec, 10);
    let mut p = Playback::open(&path, (320, 180)).unwrap();
    let out = p.picture_size();
    let frames = reference(&path, out);
    assert_eq!(frames.len(), 600, "the test clip has 600 frames");
    let mut targets = times(20, p.duration());
    // The edges: the start, a frame time exactly, the last frame, the end.
    targets.extend([0.0, 5.0, frames[599].0, p.duration()]);
    for t in targets {
        p.seek(t);
        let image = settle_frame(&mut p);
        let (want_time, want_hash) = frame_at(&frames, t);
        let got = p.image_time().unwrap();
        assert!(
            (got - want_time).abs() < 1e-6,
            "{codec:?}: a seek to {t:.4} s shows {got:.4} s, the frame of that time is {want_time:.4} s"
        );
        assert_eq!(
            image_hash(&image),
            want_hash,
            "{codec:?}: the pixels of {t:.4} s"
        );
    }
}

/// Acceptance 2, first part: a seek gives the frame of its time (20 times and the edges).
#[test]
fn a_seek_gives_the_frame_of_its_time_h264() {
    check_seeks(TestCodec::H264);
}

/// The same for AV1, which fn8 also writes.
#[test]
fn a_seek_gives_the_frame_of_its_time_av1() {
    check_seeks(TestCodec::Av1);
}

/// Acceptance 2, second part: 50 seeks in 1 s end on the frame of the last seek, and no
/// picture of an older seek shows after a newer seek.
#[test]
fn fifty_seeks_in_one_second_end_on_the_last() {
    let path = small(TestCodec::H264, 10);
    let mut p = Playback::open(&path, (320, 180)).unwrap();
    let frames = reference(&path, p.picture_size());
    settle_frame(&mut p);
    let targets = times(50, p.duration());
    let started = Instant::now();
    for (i, t) in targets.iter().enumerate() {
        p.seek(*t);
        let before = p.image_time();
        if p.advance() {
            let shown = p.image_time().unwrap();
            assert!(
                (shown - frame_at(&frames, *t).0).abs() < 1e-6,
                "after seek {i} to {t:.3} s, the picture of {shown:.3} s (before: {before:?}) showed"
            );
        }
        // 50 seeks spread over 1 s, as a drag of the playhead.
        let next = started + Duration::from_millis(20 * (i as u64 + 1));
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    let last = *targets.last().unwrap();
    let image = settle_frame(&mut p);
    let (want_time, want_hash) = frame_at(&frames, last);
    assert!((p.image_time().unwrap() - want_time).abs() < 1e-6);
    assert_eq!(image_hash(&image), want_hash);
    eprintln!(
        "50 seeks in {:.2} s: the decoder started {} of them",
        started.elapsed().as_secs_f64(),
        p.stats().seeks - 1
    );
    // A burst: 50 seeks with no wait. The decoder skips the older ones.
    let before = p.stats().seeks;
    for t in times(50, p.duration()).into_iter().rev() {
        p.seek(t);
    }
    let image = settle_frame(&mut p);
    let (want_time, want_hash) = frame_at(&frames, times(50, p.duration())[0]);
    assert!((p.image_time().unwrap() - want_time).abs() < 1e-6);
    assert_eq!(image_hash(&image), want_hash);
    let started_seeks = p.stats().seeks - before;
    eprintln!("a burst of 50 seeks: the decoder started {started_seeks}");
    assert!(started_seeks < 50, "no older seek was dropped");
}

/// Acceptance 3: with a sound clock that runs 2 % fast, the picture stays within 1 frame of
/// the clock for 30 s, and the dropped frames are counted.
#[test]
fn the_picture_follows_a_fast_sound_clock() {
    let path = small(TestCodec::H264, 40);
    let time = Arc::new(ManualTime::default());
    let mut p = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
    let log = Arc::new(Log::default());
    p.set_sound(
        Box::new(MarkSource {
            format: SoundFormat {
                sample_rate: 48_000,
                channels: 2,
            },
            at: 0.0,
        }),
        Box::new(FakeOutput {
            time: time.clone(),
            speed: 1.02,
            log: Arc::clone(&log),
        }),
    );
    settle_frame(&mut p);
    assert_eq!(
        log.opens.load(Ordering::Relaxed),
        0,
        "no stream before the first play"
    );
    p.play();
    let ticks = 30 * 60;
    let mut worst: f64 = 0.0;
    for _ in 0..ticks {
        time.advance(FRAME);
        p.settle_sound();
        p.settle();
        p.advance();
        p.image();
        let error = (p.image_time().unwrap() - p.position()).abs();
        worst = worst.max(error);
    }
    let stats = p.stats();
    eprintln!(
        "fast clock: worst {:.2} ms, shown {}, dropped {}, position {:.3} s",
        worst * 1000.0,
        stats.shown,
        stats.dropped,
        p.position()
    );
    assert_eq!(log.opens.load(Ordering::Relaxed), 1);
    assert!(
        (p.position() - 30.0 * 1.02).abs() < 0.05,
        "the sound is the clock: {:.3} s after 30 s",
        p.position()
    );
    assert!(
        worst <= FRAME,
        "the picture is {:.2} ms from the clock",
        worst * 1000.0
    );
    // The clock runs 2 % fast: about 36 of 1836 frames cannot show at 60 draws per second.
    assert!(
        (25..=50).contains(&stats.dropped),
        "{} dropped frames counted",
        stats.dropped
    );
    assert!(stats.shown + stats.dropped >= 1830);
}

/// Acceptance 4: a paused player decodes 0 frames in 5 s.
#[test]
fn a_paused_player_decodes_nothing() {
    let path = small(TestCodec::H264, 10);
    let mut p = Playback::open(&path, (320, 180)).unwrap();
    settle_frame(&mut p);
    p.play();
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        p.advance();
        p.image();
        std::thread::sleep(Duration::from_millis(16));
    }
    p.pause();
    p.settle();
    let before = p.stats();
    std::thread::sleep(Duration::from_secs(5));
    p.advance();
    let after = p.stats();
    assert!(before.decoded > 0);
    assert_eq!(after.decoded, before.decoded, "decoded while paused");
    assert_eq!(after.converted, before.converted, "converted while paused");
}

/// The sound: the output opens on the first play, a seek while playing moves the source,
/// and a paused player takes no samples.
#[test]
fn the_sound_opens_on_play_and_follows_seeks() {
    let path = small(TestCodec::H264, 10);
    let time: Arc<dyn TimeSource> = Arc::new(Monotonic::new());
    let mut p = Playback::open_with(&path, (320, 180), Arc::clone(&time)).unwrap();
    let log = Arc::new(Log::default());
    p.set_sound(
        Box::new(MarkSource {
            format: SoundFormat {
                sample_rate: 48_000,
                channels: 2,
            },
            at: -1.0,
        }),
        Box::new(FakeOutput {
            time,
            speed: 1.0,
            log: Arc::clone(&log),
        }),
    );
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(log.opens.load(Ordering::Relaxed), 0);
    p.seek(2.0);
    p.play();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(log.opens.load(Ordering::Relaxed), 1);
    assert!(log.frames.load(Ordering::Relaxed) > 0);
    let last = || *log.firsts.lock().unwrap().last().unwrap();
    assert_eq!(last(), 2.0);
    p.seek(5.0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(last(), 5.0, "the source moved with the seek");
    assert!(p.position() > 5.0, "the clock runs on the sound");
    p.pause();
    std::thread::sleep(Duration::from_millis(50));
    let frames = log.frames.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        log.frames.load(Ordering::Relaxed),
        frames,
        "samples taken while paused"
    );
    p.play();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        log.opens.load(Ordering::Relaxed),
        1,
        "the stream opens once"
    );
}

/// A host view for the element tests.
struct Host {
    player: Entity<Player>,
}

impl Render for Host {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        video(&self.player)
    }
}

/// The element plays through the frame loop of GPUI (the test platform, no GPU): it draws
/// only when a new frame is due, and keeps no picture alive after it left the screen, so
/// the image atlas can hold at most the picture on the screen and the one before it. The GPU
/// test `gpu_atlas_keeps_two_frames` (examples/bench.rs) measures the GPU memory itself.
#[test]
fn the_element_lets_each_old_picture_go() {
    let path = small(TestCodec::H264, 31);
    let time = Arc::new(ManualTime::default());
    let playback = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
    let mut cx = TestAppContext::single();
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        player: Player::with_playback(playback, window, cx),
    });
    let player = host.read_with(cx, |h, _| h.player.clone());
    // The first frame: the decoder wakes the window.
    player.read_with(cx, |p, _| p.playback().settle());
    cx.run_until_parked();
    let first = player.read_with(cx, |p, _| p.image_time());
    assert_eq!(first, Some(0.0), "the first frame shows with no play");
    player.update(cx, |p, cx| p.play(cx));
    cx.run_until_parked();
    let drawn: Mutex<Vec<Weak<RenderImage>>> = Mutex::new(Vec::new());
    let mut last_time = None;
    let mut draws_without_change = 0;
    for _ in 0..30 * 60 {
        time.advance(FRAME);
        player.read_with(cx, |p, _| p.playback().settle());
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
        let (now, image) =
            player.read_with(cx, |p, _| (p.image_time(), p.playback().current_image()));
        if now == last_time {
            draws_without_change += 1;
        } else if let Some(image) = image {
            drawn.lock().unwrap().push(Arc::downgrade(&image));
        }
        last_time = now;
    }
    let stats = player.read_with(cx, |p, _| p.stats());
    let alive = drawn
        .lock()
        .unwrap()
        .iter()
        .filter(|w| w.strong_count() > 0)
        .count();
    eprintln!(
        "element: {} pictures drawn, {} alive, shown {}, dropped {}",
        drawn.lock().unwrap().len(),
        alive,
        stats.shown,
        stats.dropped
    );
    assert!(stats.shown >= 1790, "{} frames shown in 30 s", stats.shown);
    assert!(alive <= 2, "{alive} drawn pictures are still alive");
    assert!(
        draws_without_change <= 2,
        "{draws_without_change} frames of the window showed no new picture"
    );
}

/// A new copy of the small H.264 test clip for a test that renames and deletes it:
/// `<name>.mp4` in the folder `moved` of the test clips. Returns the copy and the name that
/// it moves to.
fn clip_copy(name: &str) -> (PathBuf, PathBuf) {
    let source = small(TestCodec::H264, 10);
    let dir = clip_dir().join("moved");
    std::fs::create_dir_all(&dir).expect("make the folder of the copies");
    let copy = dir.join(format!("{name}.mp4"));
    let moved = dir.join(format!("{name}-kept.mp4"));
    for old in [&copy, &moved] {
        match std::fs::remove_file(old) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("remove the old copy {}: {e}", old.display()),
        }
    }
    std::fs::copy(&source, &copy).expect("copy the test clip");
    (copy, moved)
}

/// Plays `frames` frames on the manual clock: the clock moves 1 frame, the decoder settles,
/// and the picture takes the frame that is due.
fn play_frames(p: &mut Playback, time: &ManualTime, frames: usize) {
    for _ in 0..frames {
        time.advance(FRAME);
        p.settle();
        p.advance();
        p.image();
    }
}

/// The picture of `p` is the frame of its time in `frames` (the reference of the clip), to
/// the pixel.
fn assert_reference(p: &Playback, frames: &[(f64, u64)], what: &str) {
    let time = p.image_time().expect("a picture");
    let image = p.current_image().expect("a picture");
    let (want_time, want_hash) = frame_at(frames, time);
    assert!(
        (want_time - time).abs() < 1e-6,
        "{what}: {time:.4} s is no frame time"
    );
    assert_eq!(
        image_hash(&image),
        want_hash,
        "{what}: the pixels of {time:.4} s"
    );
}

/// WP-GP16 acceptance 1 and 2: a rename of the clip succeeds while a player reads it, the
/// player decodes 30 more frames and seeks in the moved file, and a delete succeeds while
/// the player is still open. With `playing`, the rename comes while the clip plays and the
/// decoder thread works.
fn check_rename_and_delete(name: &str, playing: bool) {
    let (path, moved) = clip_copy(name);
    let time = Arc::new(ManualTime::default());
    let mut p = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
    let frames = reference(&small(TestCodec::H264, 10), p.picture_size());
    settle_frame(&mut p);
    if playing {
        p.play();
        play_frames(&mut p, &time, 10);
        // The decoder decodes the next frame while the clip is renamed.
        time.advance(FRAME);
        p.advance();
        p.image();
    }
    assert!(p.stats().decoded >= 1, "the player decoded a frame");

    std::fs::rename(&path, &moved).expect("rename a clip that an open player reads");
    assert!(
        !path.exists() && moved.exists(),
        "the clip has its new name"
    );

    let decoded = p.stats().decoded;
    let shown = p.image_time().expect("a picture");
    p.play();
    // The queue of the decoder holds up to 3 frames that it decoded before the rename, so the
    // picture moves 33 frames.
    play_frames(&mut p, &time, 33);
    assert!(
        p.stats().decoded >= decoded + 30,
        "{} frames decoded after the rename",
        p.stats().decoded - decoded
    );
    let now = p.image_time().expect("a picture");
    assert!(
        now >= shown + 32.5 * FRAME,
        "the picture moved from {shown:.4} s to {now:.4} s in 33 frames"
    );
    assert_reference(&p, &frames, "33 frames after the rename");

    // The seek reads the index and the data of the moved file.
    p.seek(2.5);
    settle_frame(&mut p);
    let at = p.image_time().expect("a picture");
    assert!((at - 2.5).abs() < 1e-6, "the seek to 2.5 s shows {at:.4} s");
    assert_reference(&p, &frames, "the seek after the rename");

    std::fs::remove_file(&moved).expect("delete a clip that an open player reads");
    // Windows keeps the data until the last handle closes: the player goes on.
    p.seek(7.25);
    settle_frame(&mut p);
    assert_reference(&p, &frames, "the seek after the delete");
    play_frames(&mut p, &time, 10);
    assert_reference(&p, &frames, "10 frames after the delete");
    p.pause();
    drop(p);
    assert!(!moved.exists(), "the clip is gone after the player closed");
}

/// WP-GP16 acceptance 1: a paused player that decoded a frame lets the clip go.
#[test]
fn a_paused_player_lets_its_clip_move_and_go() {
    check_rename_and_delete("paused", false);
}

/// WP-GP16 acceptance 2: a playing player lets the clip go while its decoder thread works.
#[test]
fn a_playing_player_lets_its_clip_move_and_go() {
    check_rename_and_delete("playing", true);
}

/// WP-GP16 acceptance 3: `probe` works beside an open player, and neither blocks a rename:
/// also not an input of `probe` that is still open.
#[test]
fn probe_beside_an_open_player_lets_the_clip_move() {
    let (path, moved) = clip_copy("probe");
    let mut p = Playback::open(&path, (320, 180)).unwrap();
    settle_frame(&mut p);
    let info = probe(&path).expect("probe beside an open player");
    assert_eq!(&info, p.info(), "probe and the player read the same facts");
    // The input that `probe` opens, held open as a probe in progress.
    let input = open_input(&path).expect("open the clip a third time");
    std::fs::rename(&path, &moved).expect("rename beside a player and a probe");
    drop(input);
    assert_eq!(probe(&moved).expect("probe the moved clip"), info);
    p.seek(5.0);
    settle_frame(&mut p);
    let at = p.image_time().expect("a picture");
    assert!((at - 5.0).abs() < 1e-6, "the seek to 5.0 s shows {at:.4} s");
    std::fs::remove_file(&moved).expect("delete beside an open player");
    drop(p);
    assert!(!moved.exists(), "the clip is gone after the player closed");
}

/// An open that fails frees its I/O context and closes the file: after a failed `probe` and
/// a failed `Playback::open`, an open of the file that shares nothing succeeds. Both files
/// fail inside the open of FFmpeg: a file that is no clip, and the first 4 KB of a clip (the
/// test clip has its index at its end). A failure after that open has no test.
#[cfg(windows)]
#[test]
fn a_failed_open_closes_the_file() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let dir = clip_dir().join("moved");
    std::fs::create_dir_all(&dir).expect("make the folder of the copies");
    let clip = std::fs::read(small(TestCodec::H264, 10)).expect("read the test clip");
    for (name, bytes) in [
        ("not-a-clip.mp4", b"not a clip".as_slice()),
        ("part-of-a-clip.mp4", &clip[..4096]),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write the file");
        assert!(probe(&path).is_err(), "{name}: probe");
        assert!(Playback::open(&path, (320, 180)).is_err(), "{name}: open");
        let alone = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path);
        assert!(alone.is_ok(), "{name}: a handle is still open: {alone:?}");
        drop(alone);
        std::fs::remove_file(&path).expect("delete the file");
    }
}

/// The picture of `player` on the screen, if any.
fn picture_of(player: &Entity<Player>, cx: &mut VisualTestContext) -> Option<Arc<RenderImage>> {
    player.read_with(cx, |p, _| p.playback().current_image())
}

/// True when the image atlas of the window holds `image`.
fn in_atlas(image: &RenderImage, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.has_image_atlas_entry(image))
}

/// WP-GP16 acceptance 4, on the test platform of GPUI (its headless atlas, no GPU): after
/// `release_pictures` the player holds 0 pictures, and after the next frame of the window
/// the atlas holds no picture that the player gave GPUI: not the picture on the screen and
/// not a picture that waits for its drop. The test holds each picture, so only a drop
/// removes it from the atlas (GPUI also clears a picture whose last handle went).
#[test]
fn release_pictures_leaves_no_picture_in_the_atlas() {
    let path = small(TestCodec::H264, 10);
    let time = Arc::new(ManualTime::default());
    let playback = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
    let mut cx = TestAppContext::single();
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        player: Player::with_playback(playback, window, cx),
    });
    let player = host.read_with(cx, |h, _| h.player.clone());
    player.read_with(cx, |p, _| p.playback().settle());
    cx.run_until_parked();
    let mut drawn: Vec<Arc<RenderImage>> = Vec::new();
    drawn.extend(picture_of(&player, cx));
    player.update(cx, |p, cx| p.play(cx));
    cx.run_until_parked();
    for _ in 0..10 {
        time.advance(FRAME);
        player.read_with(cx, |p, _| p.playback().settle());
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
        if let Some(image) = picture_of(&player, cx)
            && !drawn.iter().any(|d| Arc::ptr_eq(d, &image))
        {
            drawn.push(image);
        }
    }
    player.update(cx, |p, cx| p.pause(cx));
    cx.run_until_parked();
    assert!(drawn.len() >= 8, "{} pictures drawn", drawn.len());
    let on_screen = picture_of(&player, cx).expect("a picture on the screen");
    assert!(
        in_atlas(&on_screen, cx),
        "the picture on the screen is in the atlas"
    );

    // A seek with no draw: the picture of the screen waits for its drop, the new one is next.
    // No draw runs until the executor of the test runs.
    player.update(cx, |p, _| {
        p.playback_mut().seek(5.0);
        p.playback().settle();
        p.playback_mut().advance();
    });
    let next = picture_of(&player, cx).expect("the picture of the seek");
    assert!(!Arc::ptr_eq(&next, &on_screen));
    assert!(
        in_atlas(&on_screen, cx),
        "the picture that waits for its drop is in the atlas"
    );

    cx.update(|window, cx| player.update(cx, |p, cx| p.release_pictures(window, cx)));
    let held = player.read_with(cx, |p, _| p.playback().held_pictures());
    assert_eq!(held, 0, "pictures held after release_pictures");
    // GPUI removes the picture of the last frame when the window draws its next frame: the
    // call asked for that frame.
    cx.run_until_parked();
    let left = drawn.iter().filter(|image| in_atlas(image, cx)).count();
    assert_eq!(left, 0, "pictures of the player left in the atlas");
    assert!(
        picture_of(&player, cx).is_none(),
        "the next frame drew no picture"
    );
}

/// True in a debug build, where the `perf_` numbers mean nothing: the tests then say so and
/// measure nothing.
fn debug_build() -> bool {
    if cfg!(debug_assertions) {
        eprintln!(
            "perf_ tests measure a release build: cargo test -p fn8-player --release -- --ignored perf_"
        );
    }
    cfg!(debug_assertions)
}

/// Acceptance 1: decode and convert of the 1600 x 900, 60 fps H.264 clip at 1110 x 625 take
/// at most 8.0 ms for each frame on average. Run it in a release build:
/// `cargo test -p fn8-player --release -- --ignored perf_`.
#[test]
#[ignore = "perf: run with --release -- --ignored perf_"]
fn perf_decode_and_convert_900p_h264() {
    if debug_build() {
        return;
    }
    let path = clip_900p_h264();
    let mut p = Playback::open_with(&path, (1110, 625), Arc::new(ManualTime::default())).unwrap();
    assert_eq!(p.picture_size(), (1110, 624));
    settle_frame(&mut p);
    // Decode all frames as fast as the decoder can: no clock, the queue is emptied at once.
    let base = p.stats();
    let started = Instant::now();
    let mut seen = 0;
    let total = 30 * 60 - 1;
    // The clock stands (manual time): no frame is late, and the decoder runs as fast as it
    // can while the test empties the queue.
    p.play();
    while seen < total && started.elapsed() < Duration::from_secs(120) {
        while let Ok(frame) = p.decoder_frames().try_recv() {
            drop(frame);
            seen += 1;
        }
        std::thread::sleep(Duration::from_micros(500));
    }
    let wall = started.elapsed().as_secs_f64();
    let s = p.stats();
    let frames = (s.converted - base.converted) as f64;
    let decode = (s.decode_time - base.decode_time).as_secs_f64() * 1000.0 / frames;
    let convert = (s.convert_time - base.convert_time).as_secs_f64() * 1000.0 / frames;
    eprintln!(
        "900p60 H.264 -> 1110x624: {frames} frames in {wall:.2} s, decode {decode:.2} ms, convert {convert:.2} ms, sum {:.2} ms per frame",
        decode + convert
    );
    assert_eq!(s.dropped, 0, "frames skipped as late");
    assert!(frames >= total as f64);
    assert!(
        decode + convert <= 8.0,
        "{:.2} ms per frame",
        decode + convert
    );
}

/// The time from a seek to its frame, paused (the decoder part of the seek; the window adds
/// one frame of the display). Prints the numbers for `docs/research/gpui-player.md`.
#[test]
#[ignore = "perf: run with --release -- --ignored perf_"]
fn perf_seek_time() {
    if debug_build() {
        return;
    }
    for (name, spec, area) in bench_clips() {
        let path = clip(spec);
        let mut p = Playback::open(&path, area).unwrap();
        settle_frame(&mut p);
        let mut ms: Vec<f64> = times(20, p.duration())
            .into_iter()
            .map(|t| {
                let started = Instant::now();
                p.seek(t);
                settle_frame(&mut p);
                started.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        eprintln!(
            "seek {name} at {}x{}: mean {mean:.1} ms, median {:.1} ms, max {:.1} ms",
            p.picture_size().0,
            p.picture_size().1,
            ms[ms.len() / 2],
            ms[ms.len() - 1]
        );
    }
}

/// The decode and convert time for each clip and area of the table of the brief.
#[test]
#[ignore = "perf: run with --release -- --ignored perf_"]
fn perf_decode_table() {
    if debug_build() {
        return;
    }
    for (name, spec, area) in bench_clips() {
        let path = clip(spec);
        // A clock that stands: no frame is late, and the decoder runs as fast as it can.
        let mut p = Playback::open_with(&path, area, Arc::new(ManualTime::default())).unwrap();
        settle_frame(&mut p);
        let base = p.stats();
        let started = Instant::now();
        p.play();
        let mut seen = 0;
        while seen < 600 && started.elapsed() < Duration::from_secs(120) {
            while p.decoder_frames().try_recv().is_ok() {
                seen += 1;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
        let wall = started.elapsed().as_secs_f64();
        let s = p.stats();
        let frames = (s.converted - base.converted) as f64;
        let decode = (s.decode_time - base.decode_time).as_secs_f64() * 1000.0 / frames;
        let convert = (s.convert_time - base.convert_time).as_secs_f64() * 1000.0 / frames;
        let image = (s.image_time - base.image_time).as_secs_f64() * 1000.0 / frames;
        eprintln!(
            "{name} -> {}x{}: decode {decode:.2} ms, scale {:.2} ms, image {image:.2} ms, sum {:.2} ms per frame, {:.0} frames per second at most",
            p.picture_size().0,
            p.picture_size().1,
            convert - image,
            decode + convert,
            frames / wall
        );
    }
}

/// The clips and areas of the table of the brief.
fn bench_clips() -> Vec<(&'static str, ClipSpec, (u32, u32))> {
    let spec = |width, height, codec, bitrate| ClipSpec {
        width,
        height,
        fps: 60,
        seconds: 30,
        codec,
        bitrate,
    };
    let h900 = spec(1600, 900, TestCodec::H264, 6_000_000);
    let a900 = spec(1600, 900, TestCodec::Av1, 6_000_000);
    let h1440 = spec(2560, 1440, TestCodec::H264, 12_000_000);
    let mut out = Vec::new();
    for area in [(1110, 625), (2200, 1238)] {
        out.push(("900p60 H.264", h900, area));
        out.push(("900p60 AV1", a900, area));
        out.push(("1440p60 H.264", h1440, area));
    }
    out
}

/// A cached view that draws the picture of a player (the picture of the editor, a part with
/// a fixed box: `AnyView::cached`). It observes nothing and counts its draws.
struct Picture {
    player: Entity<Player>,
    draws: Arc<std::sync::atomic::AtomicUsize>,
}

impl Render for Picture {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.draws.fetch_add(1, Ordering::Relaxed);
        video(&self.player)
    }
}

/// A host view that draws [`Picture`] as a cached view, as the screens of the app do.
struct CachedHost {
    picture: Entity<Picture>,
}

impl Render for CachedHost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut style = gpui::StyleRefinement::default();
        style.size.width = Some(gpui::relative(1.).into());
        style.size.height = Some(gpui::relative(1.).into());
        gpui::AnyView::from(self.picture.clone()).cached(style)
    }
}

/// WP-GP18 item 6.1: a paused seek from code shows its frame in a cached view that observes
/// nothing (the frame arrives later from the decoder: the wake notifies the view that drew
/// the picture), and a play from code starts the frames there.
#[test]
fn a_paused_seek_and_a_play_show_in_a_cached_view() {
    let path = small(TestCodec::H264, 10);
    let time = Arc::new(ManualTime::default());
    let playback = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
    let draws = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut cx = TestAppContext::single();
    let counted = Arc::clone(&draws);
    let (host, cx) = cx.add_window_view(move |window, cx| {
        let player = Player::with_playback(playback, window, cx);
        CachedHost {
            picture: cx.new(|_| Picture {
                player,
                draws: counted,
            }),
        }
    });
    let player = host.read_with(cx, |h, cx| h.picture.read(cx).player.clone());
    player.read_with(cx, |p, _| p.playback().settle());
    cx.run_until_parked();
    assert_eq!(player.read_with(cx, |p, _| p.image_time()), Some(0.0));
    let before = draws.load(Ordering::Relaxed);

    player.update(cx, |p, cx| p.seek(5.0, cx));
    player.read_with(cx, |p, _| p.playback().settle());
    cx.run_until_parked();
    let shown = player
        .read_with(cx, |p, _| p.image_time())
        .expect("a picture");
    assert!(
        (shown - 5.0).abs() < FRAME,
        "the cached view shows the frame of {shown} s after a seek to 5 s"
    );
    assert!(
        draws.load(Ordering::Relaxed) > before,
        "the cached view drew"
    );

    // A play from code: the frames go on in the cached view.
    player.update(cx, |p, cx| p.play(cx));
    cx.run_until_parked();
    for _ in 0..30 {
        time.advance(FRAME);
        player.read_with(cx, |p, _| p.playback().settle());
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }
    let played = player
        .read_with(cx, |p, _| p.image_time())
        .expect("a picture");
    assert!(
        played > 5.25,
        "the play reached {played} s in the cached view"
    );
}

/// WP-GP18 item 6.2: a looping player plays from the start at the end, with no pause; with
/// no loop it pauses at the end.
#[test]
fn a_looping_player_plays_again_from_the_start() {
    let path = small(TestCodec::H264, 2);
    for looping in [true, false] {
        let time = Arc::new(ManualTime::default());
        let mut p = Playback::open_with(&path, (320, 180), time.clone()).unwrap();
        p.set_looping(looping);
        p.play();
        // Past the end of the 2 s clip.
        time.advance(2.1);
        p.settle();
        p.advance();
        assert_eq!(
            p.is_playing(),
            looping,
            "playing after the end, loop {looping}"
        );
        if looping {
            assert!(p.position() < 0.5, "the loop is at {} s", p.position());
            // The frames of the start come again.
            p.settle();
            p.advance();
            let start = p.image_time().expect("a picture of the start");
            assert!(start < 0.5, "the picture of the loop is at {start} s");
        }
    }
}

/// WP-GP18 item 6.2: `video(..).cover()` puts a picture of another shape over its box and
/// cuts it there; the default puts it inside with bars.
#[test]
fn a_cover_picture_covers_its_box_and_a_fit_picture_lies_inside() {
    use gpui::{Bounds, point, px, size};
    let bounds = Bounds {
        origin: point(px(10.0), px(20.0)),
        size: size(px(160.0), px(90.0)),
    };
    // 4:3 in a 16:9 box.
    let cover = crate::view::picture_bounds(bounds, (400, 300), true);
    assert_eq!(cover.size, size(px(160.0), px(120.0)));
    assert_eq!(cover.origin, point(px(10.0), px(5.0)));
    let fit = crate::view::picture_bounds(bounds, (400, 300), false);
    assert_eq!(fit.size, size(px(120.0), px(90.0)));
    assert_eq!(fit.origin, point(px(30.0), px(20.0)));
}

/// The open of a clip runs on any thread: the window gets a [`Playback`] that another thread
/// opened ([`Player::with_playback`]), with no wait for FFmpeg on the thread of the window.
#[test]
fn a_playback_opened_on_another_thread_plays_in_a_window() {
    let path = small(TestCodec::H264, 10);
    let playback = std::thread::spawn(move || Playback::open(&path, (320, 180)))
        .join()
        .expect("the thread of the open")
        .expect("the open");
    let mut cx = TestAppContext::single();
    let (host, cx) = cx.add_window_view(|window, cx| Host {
        player: Player::with_playback(playback, window, cx),
    });
    let player = host.read_with(cx, |h, _| h.player.clone());
    player.read_with(cx, |p, _| p.playback().settle());
    cx.run_until_parked();
    assert!(player.read_with(cx, |p, _| p.image_time()).is_some());
}
