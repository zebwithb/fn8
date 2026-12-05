//! `fn8-native`: the spike window, offscreen screenshots, and headless measurements.
//!
//! ```text
//! fn8-native                              open the window (only the owner runs this)
//! fn8-native shots <dir> [clip]           PNGs of the library (dark, light) and the player
//! fn8-native bench idle <seconds>         the library screen without a window, idle
//! fn8-native bench play <clip> <seconds>  the player without a window, playing
//! ```
//!
//! `shots` and `bench` draw into memory: no window, no sound (unless
//! `FN8_ALLOW_AUDIO_RENDER=1`), no clipboard. They read the library from a copy of its database.
//! `bench` reads `FN8_SCALE` (display scale, default 1) and `FN8_THREADS` (CPUI drawing
//! threads; default: CPUI decides by the redrawn area).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use cpui::{App, Appearance, Bitmap, Context, Options, Ui, Waker};
use fn8_native::data::{self, LibraryData};
use fn8_native::render;
use fn8_native::status;
use fn8_native::theme::{DARK, LIGHT, Tokens, fonts};
use fn8_native::ui::Fn8App;

/// The window size of the mockups.
const SIZE: (f32, f32) = (1280.0, 800.0);

fn main() -> ExitCode {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] => window(),
        ["shots", dir] => shots(Path::new(dir), None),
        ["shots", dir, clip] => shots(Path::new(dir), Some(Path::new(clip))),
        ["bench", "idle", secs] => parse_secs(secs).and_then(|s| bench(started, None, s)),
        ["bench", "play", clip, secs] => {
            parse_secs(secs).and_then(|s| bench(started, Some(Path::new(clip)), s))
        }
        _ => Err(
            "usage: fn8-native [shots <dir> [clip] | bench idle <s> | bench play <clip> <s>]"
                .to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fn8-native: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse_secs(text: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|s| *s > 0.0 && *s <= 600.0)
        .ok_or_else(|| format!("bad seconds: {text}"))
}

/// A temp folder for the database copy, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let dir = std::env::temp_dir().join(format!("fn8-native-{}", std::process::id()));
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn load() -> Result<LibraryData, String> {
    let scratch = Scratch::new();
    data::load_library(&scratch.0).map_err(|e| format!("library: {e}"))
}

fn config_dark() -> bool {
    let Ok((config, _, _)) = data::user_paths() else {
        return true;
    };
    let text = std::fs::read_to_string(config).unwrap_or_default();
    let config: fn8_types::config::Config = toml::from_str(&text).unwrap_or_default();
    !matches!(config.ui.theme, fn8_types::config::Theme::Light)
}

/// The app in a window. On the first frame it styles the window frame and starts the status
/// watch with the window's waker.
struct WindowApp {
    app: Fn8App,
    styled: bool,
    watching: bool,
}

impl App for WindowApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.styled {
            self.styled = fn8_native::win::style_windows(self.app.dark) > 0;
        }
        if !self.watching {
            self.watching = true;
            let waker = ui.waker();
            status::watch(Arc::clone(&self.app.recorder), move || waker.wake());
        }
        self.app.ui(ui);
    }

    fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: cpui::Rect) {
        self.app.paint(tag, frame, rect);
    }
}

fn window() -> Result<(), String> {
    let dark = config_dark();
    let app = Fn8App::new(load()?, dark);
    let icon = Bitmap::from_png(include_bytes!("../../fn8-ui/icons/32x32.png"))
        .map_err(|e| e.to_string())?;
    let options = Options::new("fn8")
        .size(SIZE.0, SIZE.1)
        .min_size(960, 600)
        .fonts(fonts())
        .themes(LIGHT.theme(), DARK.theme())
        .appearance(if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        })
        .icon(icon);
    let app = WindowApp {
        app,
        styled: false,
        watching: false,
    };
    cpui::run(options, app).map_err(|e| e.to_string())
}

fn shots(dir: &Path, clip: Option<&Path>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let data = load()?;
    let recorder = status::fetch(Duration::from_millis(800));
    let paths: Vec<PathBuf> = data.clips.iter().map(|c| c.path.clone()).collect();
    let clip = clip
        .map(Path::to_path_buf)
        .or_else(|| data.clips.first().map(|c| c.path.clone()))
        .ok_or("the library has no clip for the player shot")?;
    for dark in [true, false] {
        let mut app = Fn8App::new(data.clone(), dark);
        app.load_thumbs = false;
        app.thumbs.load_now(&paths);
        *app.recorder.lock().unwrap_or_else(|p| p.into_inner()) = recorder.clone();
        let mut target = render::target(SIZE.0, SIZE.1, 1.0).map_err(|e| e.to_string())?;
        let mut ctx = Context::new(Tokens::of(dark).theme());
        render::draw(&mut ctx, &mut target, &mut app, 4);
        let name = if dark {
            "library-dark"
        } else {
            "library-light"
        };
        report(name, &target, &app, dir)?;
        if dark {
            app.video_max = (1280, 640);
            app.open_clip(&clip, Arc::new(|| {}));
            if let Some(player) = app.player.as_mut() {
                player.seek(10.0);
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                render::draw(&mut ctx, &mut target, &mut app, 1);
                let ready = app.player.as_ref().is_some_and(|p| {
                    p.peek().is_some()
                        && p.waveform
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .is_some()
                });
                if ready || Instant::now() > deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            render::draw(&mut ctx, &mut target, &mut app, 3);
            report("player-dark", &target, &app, dir)?;
        }
    }
    Ok(())
}

fn report(name: &str, target: &cpui::Offscreen, app: &Fn8App, dir: &Path) -> Result<(), String> {
    let snap = target.snapshot();
    let colored = render::colored_pixels(snap, &app.drawn, 1.0).len();
    let corners = render::corner_faults(snap, &app.drawn, 1.0, 8);
    let path = dir.join(format!("{name}.png"));
    render::save_png(snap, &path).map_err(|e| e.to_string())?;
    println!(
        "{name}: {} colored chrome pixels, {} corner faults, {} controls, errors {:?} -> {}",
        colored,
        corners.len(),
        app.drawn.len(),
        app.errors,
        path.display()
    );
    for fault in corners.iter().take(8) {
        println!(
            "  corner fault at {},{}: #{:06x}",
            fault.x, fault.y, fault.color
        );
    }
    Ok(())
}

/// Draws the app headless the way the window does: one frame when something wakes it.
fn bench(started: Instant, clip: Option<&Path>, seconds: f64) -> Result<(), String> {
    let woken = Arc::new((Mutex::new(true), Condvar::new()));
    let signal = Arc::clone(&woken);
    let waker = Waker::new(move || {
        let (flag, cv) = &*signal;
        *flag.lock().unwrap_or_else(|p| p.into_inner()) = true;
        cv.notify_one();
    });
    let mut app = Fn8App::new(load()?, true);
    let loaded = started.elapsed();
    let scale = std::env::var("FN8_SCALE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(1.0);
    app.video_max = ((SIZE.0 * scale) as u32, (625.0 * scale) as u32);
    status::watch(Arc::clone(&app.recorder), {
        let waker = waker.clone();
        move || waker.wake()
    });
    let target_at = Instant::now();
    let mut target = render::target(SIZE.0, SIZE.1, scale).map_err(|e| e.to_string())?;
    if let Some(n) = std::env::var("FN8_THREADS")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        target = target.with_threads(n);
    }
    let fonts = target_at.elapsed();
    let mut ctx = Context::new(DARK.theme());
    ctx.set_waker(waker.clone());
    let frame_at = Instant::now();
    ctx.frame(&mut target, &mut app);
    println!(
        "first_frame_ms={:.1} library_ms={:.1} fonts_ms={:.1} frame_ms={:.1}",
        started.elapsed().as_secs_f64() * 1000.0,
        loaded.as_secs_f64() * 1000.0,
        fonts.as_secs_f64() * 1000.0,
        frame_at.elapsed().as_secs_f64() * 1000.0
    );
    if let Some(clip) = clip {
        let w = waker.clone();
        app.open_clip(clip, Arc::new(move || w.wake()));
        if let Some(p) = app.player.as_mut() {
            p.toggle();
        }
    }
    let begin = Instant::now();
    let end = begin + Duration::from_secs_f64(seconds);
    let (mut frames, mut draw_ns, mut max_ns) = (0u64, 0u64, 0u64);
    let mut slow: Vec<(f64, f64)> = Vec::new();
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        {
            let (flag, cv) = &*woken;
            let mut guard = flag.lock().unwrap_or_else(|p| p.into_inner());
            while !*guard {
                let (g, timeout) = cv
                    .wait_timeout(guard, end - Instant::now().min(end))
                    .unwrap_or_else(|p| p.into_inner());
                guard = g;
                if timeout.timed_out() {
                    break;
                }
            }
            *guard = false;
        }
        if Instant::now() >= end {
            break;
        }
        let t = Instant::now();
        ctx.frame(&mut target, &mut app);
        let ns = t.elapsed().as_nanos() as u64;
        frames += 1;
        draw_ns += ns;
        max_ns = max_ns.max(ns);
        if ns > 25_000_000 && slow.len() < 10 {
            slow.push((t.duration_since(begin).as_secs_f64(), ns as f64 / 1e6));
        }
        if clip.is_some() && app.player.as_ref().is_some_and(|p| !p.is_playing()) {
            break;
        }
    }
    let elapsed = begin.elapsed().as_secs_f64();
    println!(
        "frames={frames} seconds={elapsed:.2} draw_avg_ms={:.3} draw_max_ms={:.3} thumbs_bytes={} errors={}",
        draw_ns as f64 / frames.max(1) as f64 / 1e6,
        max_ns as f64 / 1e6,
        app.thumbs.bytes(),
        app.errors.len()
    );
    println!("slow_frames (at s, ms)={slow:?}");
    if let Some(p) = &app.player {
        let decoded = p.decode.frames.load(std::sync::atomic::Ordering::Relaxed);
        let busy = p.decode.busy_ns.load(std::sync::atomic::Ordering::Relaxed);
        println!(
            "player shown={} dropped={} late={} decoded={} decode_avg_ms={:.3} fps={:.2} position={:.2} video={}x{}",
            p.stats.shown,
            p.stats.dropped,
            p.stats.late,
            decoded,
            busy as f64 / decoded.max(1) as f64 / 1e6,
            p.stats.shown as f64 / elapsed,
            p.position(),
            p.peek().map_or(0, |f| f.image.width()),
            p.peek().map_or(0, |f| f.image.height()),
        );
    }
    Ok(())
}
