//! Offscreen renders of the library and the player, with the design v2 pixel checks: every
//! pixel of the UI chrome is gray (thumbnails and video excluded), every control corner is
//! square, and no error was logged. No window opens; nothing plays sound.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpui::{App, Bitmap, Color, Context, Offscreen, Rect, Ui};
use fn8_native::data::{LibraryData, LocalTime};
use fn8_native::render;
use fn8_native::theme::{Tokens, gray};
use fn8_native::ui::{Drawn, Fn8App};
use fn8_types::clip::ClipMeta;
use rsmpeg::avcodec::{AVCodec, AVCodecContext};
use rsmpeg::avformat::AVFormatContextOutput;
use rsmpeg::avutil::{AVChannelLayout, AVFrame};
use rsmpeg::ffi;

const SIZE: (f32, f32) = (1280.0, 800.0);
/// Most a corner pixel may differ from its edges (8-bit levels). A rounded corner differs
/// by the full contrast of the edge (51 levels or more in both themes).
const CORNER_TOLERANCE: i32 = 8;

fn today() -> LocalTime {
    LocalTime {
        year: 2026,
        month: 12,
        day: 5,
        hour: 12,
        minute: 0,
    }
}

/// 2026-12-05 12:00 UTC minus `hours`.
fn ms_before(hours: i64) -> i64 {
    1_796_472_000_000 - hours * 3_600_000
}

fn clip(dir: &Path, n: usize, game: &str, title: Option<&str>, hours: i64, bytes: u64) -> ClipMeta {
    ClipMeta {
        path: dir.join(format!("{game} {n}.mp4")),
        game: game.into(),
        created_unix_ms: ms_before(hours),
        duration_ms: 30_000,
        bytes,
        limit_bytes: None,
        width: 1600,
        height: 900,
        fps: 60,
        favorite: n.is_multiple_of(3),
        title: title.map(str::to_owned),
    }
}

fn sample_library(dir: &Path) -> LibraryData {
    let mut big = clip(
        dir,
        6,
        "EldenRing.exe",
        Some("Malenia, finally"),
        60,
        47_100_000,
    );
    big.limit_bytes = Some(50_000_000);
    let clips = vec![
        clip(dir, 1, "Overwatch.exe", Some("Clutch 1v3"), 1, 18_400_000),
        clip(dir, 2, "Overwatch.exe", None, 2, 18_900_000),
        clip(dir, 3, "cs2.exe", Some("Ace on Mirage"), 3, 21_300_000),
        clip(
            dir,
            4,
            "RocketLeague.exe",
            Some("Ceiling shot"),
            4,
            17_600_000,
        ),
        clip(dir, 5, "Overwatch.exe", None, 26, 15_300_000),
        big,
        clip(dir, 7, "cs2.exe", None, 80, 19_200_000),
    ];
    LibraryData::new(clips, dir.to_path_buf(), Some(50_000_000_000), 20_000_000)
}

/// A colored picture, so the gray check has to exclude the thumbnails.
fn colored_thumb(seed: u8) -> Bitmap {
    let (w, h) = (384u32, 216u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[(x as u8).wrapping_add(seed), 120, (y as u8), 255]);
        }
    }
    Bitmap::from_rgba(w, h, rgba).expect("size matches")
}

fn render_library(dark: bool) -> (Fn8App, Context, Offscreen) {
    let data = sample_library(Path::new("C:/clips"));
    let mut app = Fn8App::new(data, dark);
    app.load_thumbs = false;
    app.set_today(today());
    for (i, c) in app.data.clips.iter().enumerate() {
        app.thumbs
            .insert(c.path.clone(), colored_thumb(i as u8 * 40));
    }
    let mut target = render::target(SIZE.0, SIZE.1, 1.0).expect("fonts");
    let mut ctx = Context::new(Tokens::of(dark).theme());
    render::draw(&mut ctx, &mut target, &mut app, 4);
    (app, ctx, target)
}

fn is_gray(p: u32) -> bool {
    let (r, g, b) = ((p >> 16) & 0xff, (p >> 8) & 0xff, p & 0xff);
    r == g && g == b
}

fn controls(drawn: &[(Drawn, Rect)]) -> usize {
    drawn.iter().filter(|(k, _)| *k != Drawn::Picture).count()
}

#[test]
fn library_chrome_is_gray_and_every_corner_is_square() {
    for dark in [true, false] {
        let (app, _ctx, target) = render_library(dark);
        let snap = target.snapshot();
        let colored = render::colored_pixels(snap, &app.drawn, 1.0);
        assert!(
            colored.is_empty(),
            "dark={dark}: {} colored chrome pixels, first {:?}",
            colored.len(),
            &colored[..colored.len().min(5)]
        );
        // The thumbnails are colored: the check must really skip them.
        let all = snap.pixels.iter().filter(|&&p| !is_gray(p)).count();
        assert!(
            all > 50_000,
            "dark={dark}: thumbnails missing ({all} colored pixels)"
        );
        assert!(
            controls(&app.drawn) >= 25,
            "dark={dark}: {} controls",
            controls(&app.drawn)
        );
        let corners = render::corner_faults(snap, &app.drawn, 1.0, CORNER_TOLERANCE);
        assert!(
            corners.is_empty(),
            "dark={dark}: {} corner faults, first {:?}",
            corners.len(),
            &corners[..corners.len().min(5)]
        );
        assert!(app.errors.is_empty(), "errors: {:?}", app.errors);
        // The window background is the token: black or white.
        assert_eq!(
            snap.pixels[(500 * snap.width + 1270) as usize] & 0xffffff,
            if dark { 0 } else { 0xffffff }
        );
    }
}

/// A box drawn by a test app, to prove that the checks fail when a limit is exceeded.
struct Probe {
    radius: f32,
    color: Color,
    drawn: Vec<(Drawn, Rect)>,
}

impl App for Probe {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (_, r) = ui
            .row()
            .size(120, 40)
            .bg(self.color)
            .border(1, gray(0x8c))
            .rounded(self.radius)
            .children_with_response(|_| {});
        self.drawn = vec![(Drawn::Control, r.rect())];
    }
}

fn probe(radius: f32, color: Color) -> (Probe, Offscreen) {
    let mut app = Probe {
        radius,
        color,
        drawn: Vec::new(),
    };
    let mut target = render::target(200.0, 80.0, 1.0).expect("fonts");
    let mut ctx = Context::new(Tokens::of(true).theme());
    render::draw(&mut ctx, &mut target, &mut app, 3);
    (app, target)
}

#[test]
fn checks_fail_on_a_rounded_corner_and_on_a_hue() {
    let (square, t) = probe(0.0, gray(0x20));
    assert!(render::corner_faults(t.snapshot(), &square.drawn, 1.0, CORNER_TOLERANCE).is_empty());
    assert!(render::colored_pixels(t.snapshot(), &square.drawn, 1.0).is_empty());
    let (round, t) = probe(4.0, gray(0x20));
    assert_eq!(
        render::corner_faults(t.snapshot(), &round.drawn, 1.0, CORNER_TOLERANCE).len(),
        8,
        "each corner differs from both of its edges"
    );
    let (blue, t) = probe(0.0, Color::hex(0x2563eb));
    assert!(render::colored_pixels(t.snapshot(), &blue.drawn, 1.0).len() > 3000);
}

#[test]
fn help_tooltip_opens_on_hover_and_stays_gray() {
    let (mut app, mut ctx, mut target) = render_library(true);
    let before = target.snapshot().pixels.clone();
    let help = app
        .drawn
        .iter()
        .find(|(k, _)| *k == Drawn::Help)
        .map(|&(_, r)| r)
        .expect("the storage help glyph");
    ctx.input.pointer = Some((help.x + help.w / 2.0, help.y + help.h / 2.0));
    render::draw(&mut ctx, &mut target, &mut app, 2);
    std::thread::sleep(Duration::from_millis(250));
    render::draw(&mut ctx, &mut target, &mut app, 3);
    let snap = target.snapshot();
    let changed = before
        .iter()
        .zip(&snap.pixels)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed > 1500,
        "tooltip not drawn: {changed} pixels changed"
    );
    let colored = render::colored_pixels(snap, &app.drawn, 1.0);
    assert!(colored.is_empty(), "{} colored pixels", colored.len());
    let corners = render::corner_faults(snap, &app.drawn, 1.0, CORNER_TOLERANCE);
    assert!(corners.is_empty(), "{:?}", &corners[..corners.len().min(5)]);
}

// ---------- Player ----------

const FIXTURE_FPS: i32 = 30;
const FIXTURE_FRAMES: i64 = 90;

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>, what: &str) -> T {
    r.unwrap_or_else(|e| panic!("{what}: {e:?}"))
}

/// Writes a 3 s MP4: 320 x 180 MPEG-4 video with a moving colored bar at 30 fps, and a
/// 440 Hz stereo sine at amplitude 0.5 in AAC.
fn write_fixture(path: &Path) {
    let name = CString::new(path.to_string_lossy().as_bytes()).unwrap();
    let mut out = ok(AVFormatContextOutput::create(&name), "create mp4");
    let global = out.oformat().flags & ffi::AVFMT_GLOBALHEADER as i32 != 0;

    let vcodec = AVCodec::find_encoder(ffi::AV_CODEC_ID_MPEG4).expect("mpeg4 encoder");
    let mut venc = AVCodecContext::new(&vcodec);
    venc.set_width(320);
    venc.set_height(180);
    venc.set_pix_fmt(ffi::AV_PIX_FMT_YUV420P);
    venc.set_time_base(ffi::AVRational {
        num: 1,
        den: FIXTURE_FPS,
    });
    venc.set_framerate(ffi::AVRational {
        num: FIXTURE_FPS,
        den: 1,
    });
    venc.set_bit_rate(800_000);
    venc.set_gop_size(10);
    if global {
        venc.set_flags(venc.flags | ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32);
    }
    ok(venc.open(None), "open mpeg4");

    let acodec = AVCodec::find_encoder(ffi::AV_CODEC_ID_AAC).expect("aac encoder");
    let mut aenc = AVCodecContext::new(&acodec);
    aenc.set_sample_rate(48_000);
    aenc.set_sample_fmt(ffi::AV_SAMPLE_FMT_FLTP);
    aenc.set_ch_layout(AVChannelLayout::from_nb_channels(2).into_inner());
    aenc.set_bit_rate(128_000);
    aenc.set_time_base(ffi::AVRational {
        num: 1,
        den: 48_000,
    });
    if global {
        aenc.set_flags(aenc.flags | ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32);
    }
    ok(aenc.open(None), "open aac");

    {
        let mut s = out.new_stream();
        s.set_codecpar(venc.extract_codecpar());
        s.set_time_base(venc.time_base);
    }
    {
        let mut s = out.new_stream();
        s.set_codecpar(aenc.extract_codecpar());
        s.set_time_base(aenc.time_base);
    }
    ok(out.write_header(&mut None), "header");

    let write = |out: &mut AVFormatContextOutput, enc: &mut AVCodecContext, index: usize| {
        let tb = out.streams()[index].time_base;
        while let Ok(mut packet) = enc.receive_packet() {
            packet.rescale_ts(enc.time_base, tb);
            packet.set_stream_index(index as i32);
            ok(out.interleaved_write_frame(&mut packet), "write packet");
        }
    };

    for i in 0..FIXTURE_FRAMES {
        let mut f = AVFrame::new();
        f.set_format(ffi::AV_PIX_FMT_YUV420P);
        f.set_width(320);
        f.set_height(180);
        ok(f.get_buffer(0), "frame buffer");
        let bar = (i * 3) as usize % 320;
        // SAFETY: a YUV 4:2:0 frame of 320 x 180 has 3 planes of `linesize * rows` bytes.
        unsafe {
            for y in 0..180usize {
                let row = f.data[0].add(y * f.linesize[0] as usize);
                for x in 0..320usize {
                    *row.add(x) = if x.abs_diff(bar) < 12 {
                        235
                    } else {
                        60 + (y / 2) as u8
                    };
                }
            }
            for plane in 1..3 {
                for y in 0..90usize {
                    let row = f.data[plane].add(y * f.linesize[plane] as usize);
                    for x in 0..160usize {
                        *row.add(x) = if plane == 1 { 200 } else { 60 };
                    }
                }
            }
        }
        f.set_pts(i);
        ok(venc.send_frame(Some(&f)), "encode video");
        write(&mut out, &mut venc, 0);
    }
    ok(venc.send_frame(None), "flush video");
    write(&mut out, &mut venc, 0);

    let frame_size = aenc.frame_size.max(1024) as i64;
    let total = 48_000 * FIXTURE_FRAMES / i64::from(FIXTURE_FPS);
    let mut n = 0;
    while n < total {
        let mut f = AVFrame::new();
        f.set_format(ffi::AV_SAMPLE_FMT_FLTP);
        f.set_ch_layout(AVChannelLayout::from_nb_channels(2).into_inner());
        f.set_sample_rate(48_000);
        f.set_nb_samples(frame_size as i32);
        ok(f.get_buffer(0), "audio buffer");
        // SAFETY: a planar float frame has 2 planes of `nb_samples` floats.
        unsafe {
            for &data in &f.data[..2] {
                let plane = data as *mut f32;
                for s in 0..frame_size {
                    let t = (n + s) as f32 / 48_000.0;
                    *plane.add(s as usize) = 0.5 * (t * 440.0 * std::f32::consts::TAU).sin();
                }
            }
        }
        f.set_pts(n);
        ok(aenc.send_frame(Some(&f)), "encode audio");
        write(&mut out, &mut aenc, 1);
        n += frame_size;
    }
    ok(aenc.send_frame(None), "flush audio");
    write(&mut out, &mut aenc, 1);
    ok(out.write_trailer(), "trailer");
}

fn fixture_library(path: &Path) -> LibraryData {
    let meta = ClipMeta {
        path: path.to_path_buf(),
        game: "Fixture.exe".into(),
        created_unix_ms: ms_before(1),
        duration_ms: 3_000,
        bytes: std::fs::metadata(path).map_or(0, |m| m.len()),
        limit_bytes: None,
        width: 320,
        height: 180,
        fps: 30,
        favorite: false,
        title: Some("Fixture".into()),
    };
    LibraryData::new(vec![meta], PathBuf::from("C:/clips"), None, 20_000_000)
}

#[test]
fn player_shows_frames_and_waveform_plays_and_seeks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.mp4");
    write_fixture(&path);
    let mut app = Fn8App::new(fixture_library(&path), true);
    app.load_thumbs = false;
    app.video_max = (640, 360);
    let mut target = render::target(SIZE.0, SIZE.1, 1.0).expect("fonts");
    let mut ctx = Context::new(Tokens::of(true).theme());
    app.open_clip(&path, Arc::new(|| {}));
    assert!(app.errors.is_empty(), "{:?}", app.errors);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        render::draw(&mut ctx, &mut target, &mut app, 1);
        let p = app.player.as_ref().expect("player");
        let wave = p.waveform.lock().unwrap().is_some();
        if (p.peek().is_some() && wave) || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    render::draw(&mut ctx, &mut target, &mut app, 2);

    // Chrome checks with a frame on screen.
    let snap = target.snapshot();
    let colored = render::colored_pixels(snap, &app.drawn, 1.0);
    assert!(
        colored.is_empty(),
        "{} colored chrome pixels",
        colored.len()
    );
    let corners = render::corner_faults(snap, &app.drawn, 1.0, CORNER_TOLERANCE);
    assert!(corners.is_empty(), "{:?}", &corners[..corners.len().min(5)]);
    let video = snap.pixels.iter().filter(|&&p| !is_gray(p)).count();
    assert!(
        video > 50_000,
        "no video frame drawn ({video} colored pixels)"
    );

    let player = app.player.as_ref().unwrap();
    assert_eq!(player.info.width, 320);
    // The MP4 demuxer derives the average rate from the sample durations: 30.3 here.
    assert!(
        (player.info.fps - 30.0).abs() < 0.5,
        "fps {}",
        player.info.fps
    );
    if !fn8_native::player::audio_render_allowed() {
        assert!(!player.audio_out, "audio output must stay off");
    }
    let peaks = player
        .waveform
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .peaks
        .clone();
    let top = peaks.iter().map(|p| p.1).fold(0.0f32, f32::max);
    assert!((0.4..0.6).contains(&top), "sine peak {top}");

    // Play to the end, drawing about 120 times per second.
    app.player.as_mut().unwrap().toggle();
    let start = Instant::now();
    while app.player.as_ref().unwrap().is_playing() && start.elapsed() < Duration::from_secs(8) {
        render::draw(&mut ctx, &mut target, &mut app, 1);
        std::thread::sleep(Duration::from_millis(8));
    }
    let p = app.player.as_ref().unwrap();
    assert!(!p.is_playing(), "playback did not reach the end");
    // The unoptimized renderer of a debug build draws too slowly for 30 fps at 1280 x 800:
    // there the frames only have to move. The share of shown frames is a limit in release
    // builds.
    let least = if cfg!(debug_assertions) {
        10
    } else {
        (FIXTURE_FRAMES as u64) * 9 / 10
    };
    assert!(
        p.stats.shown >= least,
        "only {} of {FIXTURE_FRAMES} frames shown ({:?})",
        p.stats.shown,
        p.stats
    );

    // Seek: the next frame shown is at the target time.
    app.player.as_mut().unwrap().seek(1.5);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut time = -1.0;
    while Instant::now() < deadline {
        render::draw(&mut ctx, &mut target, &mut app, 1);
        if let Some(f) = app.player.as_ref().unwrap().peek()
            && (f.time - 1.5).abs() < 0.05
        {
            time = f.time;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!((time - 1.5).abs() < 0.05, "seek showed {time}");
    assert!(app.errors.is_empty(), "{:?}", app.errors);
    app.player = None;
}
