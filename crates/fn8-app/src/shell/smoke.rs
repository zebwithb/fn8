//! `fn8-ui.exe --smoke`: the release check of the app on the real data of this PC, with no
//! window that shows (WP-GP25).
//!
//! It builds the real app on the [`fn8_ui::RealBackend`] of the user, opens its window hidden
//! (never shown, never activated, so no taskbar button and no focus change), reads the Library
//! and Settings as a start does, and draws at least [`MIN_FRAMES`] frames of each of the 3
//! screens: the Library, the editor on the newest clip of the list `Clips` (when there is
//! one), and Settings. It writes 1 line for each screen to `fn8-smoke.log` in the log folder of
//! fn8 (`FN8_LOG_DIR` when set), a new file at each run, then ends by itself: exit code 0, or
//! a code above 0 with the reason in the log ([`SmokeEnd`]).
//!
//! What it does not do: it starts no recorder (the backend opens without
//! `fn8_ui::open_backend`), claims no single instance (an open app of the user stays as it
//! is), changes no setting and no clip, opens no microphone (its mic meter has no device) and
//! no sound output (a quiet model decodes no sound), runs no PC check and no update check, and
//! adds no automatic subtitles job of a closed app. Like each start of the app, the folder scan
//! adds the clips of the folder that the library does not know yet, and the thumbnail worker
//! makes the missing pictures of the clip cards.
//!
//! With `--stats` it also measures the window while it is idle: the Library for
//! [`IDLE_SECONDS`] s with a paint message each 16 ms and no change, then the frames, the CPU
//! time, the private memory and the count of the processes of the app.
//!
//! The run ends within [`TIME_LIMIT`]: a watch thread ends the process with
//! [`SmokeEnd::Timeout`] after it.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fn8_ui::mic_level::MicWatch;
use fn8_ui::{AppState, ClipFilter, ClipList, LibraryClip, RealBackend};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Point, QuitMode, WindowBounds,
    WindowHandle, WindowOptions, px, size,
};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use super::{AppView, Route, ScreenId, frame, init};
use crate::model::{AppModel, Startup};
use crate::theme::{self, Theme};
use crate::{icons, kit};

/// The frames that each screen must draw.
pub const MIN_FRAMES: u64 = 10;
/// The seconds of the idle measure of `--stats`.
pub const IDLE_SECONDS: u64 = 10;
/// The time after which the watch thread ends the run.
pub const TIME_LIMIT: Duration = Duration::from_secs(28);
/// The file of the log of the smoke run, in the log folder of fn8.
pub const LOG_FILE: &str = "fn8-smoke.log";
/// The size of the hidden window in device pixels: the size of a first start.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// The longest wait for a step: the config, the clip list, a screen.
const STEP_LIMIT: Duration = Duration::from_secs(5);
/// The time that the editor gets to open its clip before its frames count.
const EDITOR_OPEN: Duration = Duration::from_millis(1500);
/// The time between 2 paint messages: a vertical blank of a 60 Hz screen.
const PAINT_EVERY: Duration = Duration::from_millis(16);

/// How a smoke run ends: its exit code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmokeEnd {
    /// Each step worked: exit code 0.
    Pass = 0,
    /// The backend, the log or the window did not open: exit code 1.
    NoStart = 1,
    /// A screen did not open or drew fewer than [`MIN_FRAMES`] frames: exit code 2.
    Screen = 2,
    /// The app wrote an error to the log during the run: exit code 3.
    Errors = 3,
    /// The run did not end within [`TIME_LIMIT`]: exit code 4.
    Timeout = 4,
}

/// Run the smoke check and return its exit code. `stats`: also the idle measure.
pub fn run(stats: bool) -> i32 {
    let started = Instant::now();
    let counter = Counter::default();
    let log = match start_log(&counter) {
        Ok(path) => path,
        Err(error) => {
            // No log: the exit code is the only report.
            eprintln!("smoke: cannot open the log: {error}");
            return SmokeEnd::NoStart as i32;
        }
    };
    tracing::info!(
        "smoke: fn8-ui {} starts, log {}",
        env!("CARGO_PKG_VERSION"),
        log.display()
    );
    std::thread::Builder::new()
        .name("fn8-smoke-watch".into())
        .spawn(|| {
            std::thread::sleep(TIME_LIMIT);
            tracing::error!(
                "smoke: FAIL: the run did not end within {} s",
                TIME_LIMIT.as_secs()
            );
            std::process::exit(SmokeEnd::Timeout as i32);
        })
        .ok();

    let end: Arc<Mutex<(SmokeEnd, Option<Arc<AppState>>)>> =
        Arc::new(Mutex::new((SmokeEnd::NoStart, None)));
    let keep = Arc::clone(&end);
    gpui_platform::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            kit::init(cx);
            init(cx);
            let font = theme::pick_font(&cx.text_system().all_font_names());
            Theme::set_font(font, cx);
            cx.spawn(async move |cx| {
                let result = steps(stats, counter, cx).await;
                *keep.lock().unwrap_or_else(|poison| poison.into_inner()) = result;
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let (end, app) = std::mem::replace(
        &mut *end.lock().unwrap_or_else(|poison| poison.into_inner()),
        (SmokeEnd::NoStart, None),
    );
    // The end of each start: the export queue stops (it has no job), the meter stays closed.
    if let Some(app) = app {
        app.shutdown();
    }
    let seconds = started.elapsed().as_secs_f64();
    match end {
        SmokeEnd::Pass => tracing::info!("smoke: PASS in {seconds:.1} s"),
        end => tracing::error!(
            "smoke: FAIL ({end:?}, exit code {}) in {seconds:.1} s",
            end as i32
        ),
    }
    end as i32
}

/// The log of the run: a new `fn8-smoke.log` in the log folder of fn8, with the counter of the
/// errors and the warnings. Returns the path of the file.
fn start_log(counter: &Counter) -> std::io::Result<PathBuf> {
    let folder = fn8_ui::app_log::folder().unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(LOG_FILE);
    let file = std::fs::File::create(&path)?;
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(Mutex::new(file))
                .with_filter(tracing_subscriber::filter::LevelFilter::INFO),
        )
        .with(counter.clone())
        .try_init()
        .map_err(std::io::Error::other)?;
    Ok(path)
}

/// The steps of the run on the thread of the window. Returns how the run ends, and the app for
/// its shutdown.
async fn steps(
    stats: bool,
    counter: Counter,
    cx: &mut AsyncApp,
) -> (SmokeEnd, Option<Arc<AppState>>) {
    let backend = cx
        .background_spawn(async move { RealBackend::open_default() })
        .await;
    let backend = match backend {
        Ok(backend) => backend,
        Err(error) => {
            tracing::error!("smoke: FAIL: the backend did not open: {error}");
            return (SmokeEnd::NoStart, None);
        }
    };
    // The mic meter of the smoke run has no device: it never opens a microphone.
    let app = AppState::with_mic(Arc::new(backend), None, |_emit| {
        MicWatch::new(Box::new(|_, _| {
            Err("no microphone in the smoke run".to_owned())
        }))
    });
    let info = app.app_info();
    tracing::info!(
        "smoke: app {} ({}), config {}",
        info.version,
        info.sha.as_deref().unwrap_or("no sha"),
        if info.config_path.is_some() {
            "found"
        } else {
            "not found"
        }
    );
    let end = match screens(Arc::clone(&app), stats, &counter, cx).await {
        Ok(()) if counter.errors() > 0 => SmokeEnd::Errors,
        Ok(()) => SmokeEnd::Pass,
        Err(end) => end,
    };
    (end, Some(app))
}

/// Open the hidden window and check each screen.
async fn screens(
    app: Arc<AppState>,
    stats: bool,
    counter: &Counter,
    cx: &mut AsyncApp,
) -> Result<(), SmokeEnd> {
    // A quiet model: no PC check, no update check, no automatic subtitles job of a closed app,
    // no recorder start, and no sound output in the editor.
    let model = cx.update(|cx| cx.new(|cx| AppModel::new(Arc::clone(&app), Startup::Quiet, cx)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::default(),
            size: size(px(WIDTH as f32), px(HEIGHT as f32)),
        })),
        show: false,
        focus: false,
        titlebar: None,
        ..Default::default()
    };
    let opened = cx
        .update(|cx| {
            cx.open_window(options, move |window, cx| {
                cx.new(|cx| AppView::new(model, Route::Library, false, window, cx))
            })
        })
        .await;
    let window: WindowHandle<AppView> = match opened {
        Ok(window) => window,
        Err(error) => {
            tracing::error!("smoke: FAIL: the hidden window did not open: {error}");
            return Err(SmokeEnd::NoStart);
        }
    };
    let any: AnyWindowHandle = window.into();
    if frame::size_hidden_windows(WIDTH, HEIGHT) != 1 {
        tracing::warn!("smoke: the hidden window kept its size");
    }
    let model = window
        .update(cx, |view, _, _| view.model().clone())
        .map_err(|_| SmokeEnd::NoStart)?;

    // The config and the status, as the first page of a start reads them.
    let waited = wait_for(cx, STEP_LIMIT, |cx| model.read(cx).config(cx).is_some()).await;
    if !waited {
        tracing::error!("smoke: FAIL: the config did not load within 5 s");
        return Err(SmokeEnd::Screen);
    }
    let recorder = match cx.update(|cx| model.read(cx).status(cx).map(|status| status.cloned())) {
        Some(Some(status)) => format!("recorder {} {:?}", status.version, status.state),
        // The pipe of the recorder takes 1 app: an open app of the user holds it (the log has
        // the warning `another program holds the recorder pipe` then).
        Some(None) => {
            "no recorder status (the recorder does not run, or an open app holds its pipe)"
                .to_owned()
        }
        None => "recorder status not read".to_owned(),
    };

    let all = clips(&model, None, cx).await;
    let listed = clips(
        &model,
        Some(ClipFilter {
            list: Some(ClipList::Clips),
            ..ClipFilter::default()
        }),
        cx,
    )
    .await;
    let (all, listed) = match (all, listed) {
        (Ok(all), Ok(listed)) => (all, listed),
        (Err(error), _) | (_, Err(error)) => {
            tracing::error!("smoke: FAIL: Library: the clip list did not load: {error}");
            return Err(SmokeEnd::Screen);
        }
    };
    let mut failed = false;

    // 1. The Library: the screen of the start.
    let mark = counter.mark();
    let drawn = draw(&window, any, MIN_FRAMES, Duration::ZERO, cx).await;
    failed |= !report(
        &window,
        ScreenId::Library,
        &format!(
            "{} clips ({} in Clips, {} in Highlights), {recorder}",
            all.len(),
            listed.len(),
            all.len() - listed.len()
        ),
        drawn,
        counter.since(mark),
        cx,
    );

    // 2. The editor on the newest clip of the list `Clips`.
    match listed.first() {
        Some(clip) => {
            let mark = counter.mark();
            let route = Route::Editor {
                path: clip.path.clone(),
            };
            navigate(&window, route, cx);
            let drawn = draw(&window, any, MIN_FRAMES, EDITOR_OPEN, cx).await;
            failed |= !report(
                &window,
                ScreenId::Editor,
                &format!(
                    "the newest clip: {:.1} s, {}x{} at {} fps, {:.1} MB",
                    f64::from(clip.duration_ms) / 1000.0,
                    clip.width,
                    clip.height,
                    clip.fps,
                    clip.bytes as f64 / 1_000_000.0
                ),
                drawn,
                counter.since(mark),
                cx,
            );
        }
        None => tracing::info!("smoke: Editor skipped: the list Clips has no clip"),
    }

    // 3. Settings, on the section that a start opens.
    let mark = counter.mark();
    navigate(&window, Route::settings(None), cx);
    let drawn = draw(&window, any, MIN_FRAMES, Duration::ZERO, cx).await;
    failed |= !report(
        &window,
        ScreenId::Settings,
        "the config read",
        drawn,
        counter.since(mark),
        cx,
    );

    // 4. `--stats`: the Library while it is idle.
    if stats {
        navigate(&window, Route::Library, cx);
        let _ = draw(&window, any, 1, Duration::from_secs(1), cx).await;
        idle(&window, cx).await;
    }
    if failed {
        Err(SmokeEnd::Screen)
    } else {
        Ok(())
    }
}

/// The clips of `filter` (newest first), through the model as the Library reads them.
async fn clips(
    model: &gpui::Entity<AppModel>,
    filter: Option<ClipFilter>,
    cx: &mut AsyncApp,
) -> Result<Vec<LibraryClip>, String> {
    let task = cx.update(|cx| model.read(cx).call(cx, move |app| app.list_clips(filter)));
    task.await
}

/// Open `route` in the window.
fn navigate(window: &WindowHandle<AppView>, route: Route, cx: &mut AsyncApp) {
    window
        .update(cx, |view, window, cx| view.navigate(route, window, cx))
        .ok();
}

/// What a draw step measured.
#[derive(Clone, Copy, Debug, Default)]
struct Drawn {
    frames: u64,
    cpu: Duration,
    private_bytes: u64,
}

/// Draw the window again until it drew `frames` frames and `at_least` passed (or
/// [`STEP_LIMIT`]): each 16 ms a refresh of each view and a paint message, as Windows sends it
/// to a visible window.
async fn draw(
    window: &WindowHandle<AppView>,
    any: AnyWindowHandle,
    frames: u64,
    at_least: Duration,
    cx: &mut AsyncApp,
) -> Drawn {
    let count = |cx: &mut AsyncApp| window.update(cx, |view, _, _| view.frames()).unwrap_or(0);
    let start = Instant::now();
    let first = count(cx);
    let cpu = frame::process_cpu_time();
    loop {
        let drawn = count(cx).saturating_sub(first);
        let elapsed = start.elapsed();
        if (drawn >= frames && elapsed >= at_least) || elapsed >= STEP_LIMIT.max(at_least) {
            break;
        }
        any.update(cx, |_, window, _| window.refresh()).ok();
        frame::paint_hidden_windows();
        cx.background_executor().timer(PAINT_EVERY).await;
    }
    Drawn {
        frames: count(cx).saturating_sub(first),
        cpu: frame::process_cpu_time().saturating_sub(cpu),
        private_bytes: frame::private_bytes(),
    }
}

/// Write the line of `screen` and return whether it passed: the window shows `screen` and drew
/// at least [`MIN_FRAMES`] frames.
fn report(
    window: &WindowHandle<AppView>,
    screen: ScreenId,
    facts: &str,
    drawn: Drawn,
    logged: Logged,
    cx: &mut AsyncApp,
) -> bool {
    let (shown, snack) = window
        .update(cx, |view, _, cx| {
            let snack = view
                .model()
                .read(cx)
                .snack(cx)
                .map(|snack| snack.text.to_string());
            (view.route().screen(), snack)
        })
        .unwrap_or((ScreenId::Kit, None));
    let mut problems = Vec::new();
    if shown != screen {
        problems.push(format!("the window shows {shown:?}"));
    }
    if drawn.frames < MIN_FRAMES {
        problems.push(format!("{} frames, fewer than {MIN_FRAMES}", drawn.frames));
    }
    let mut line = format!(
        "smoke: {screen:?} {}: {facts}, {} frames, {:.1} ms CPU, {:.1} MB private, {} errors, {} warnings",
        if problems.is_empty() { "OK" } else { "FAIL" },
        drawn.frames,
        drawn.cpu.as_secs_f64() * 1000.0,
        drawn.private_bytes as f64 / 1_000_000.0,
        logged.errors,
        logged.warnings,
    );
    if let Some(snack) = snack {
        let _ = write!(line, ", snackbar `{snack}`");
    }
    for problem in &problems {
        let _ = write!(line, "; {problem}");
    }
    // The same message many times (a status poll each 3 s) is 1 entry with its count.
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for message in &logged.messages {
        match seen.iter_mut().find(|(text, _)| *text == message.as_str()) {
            Some((_, count)) => *count += 1,
            None => seen.push((message, 1)),
        }
    }
    for (message, count) in seen {
        let _ = write!(line, "; {count} x {message}");
    }
    if problems.is_empty() {
        tracing::info!("{line}");
    } else {
        tracing::error!("{line}");
    }
    problems.is_empty()
}

/// `--stats`: the Library for [`IDLE_SECONDS`] s with a paint message each 16 ms and no change.
async fn idle(window: &WindowHandle<AppView>, cx: &mut AsyncApp) {
    let count = |cx: &mut AsyncApp| window.update(cx, |view, _, _| view.frames()).unwrap_or(0);
    let first = count(cx);
    let cpu = frame::process_cpu_time();
    let end = Instant::now() + Duration::from_secs(IDLE_SECONDS);
    while Instant::now() < end {
        frame::paint_hidden_windows();
        cx.background_executor().timer(PAINT_EVERY).await;
    }
    let cpu = frame::process_cpu_time().saturating_sub(cpu);
    tracing::info!(
        "smoke: idle Library for {IDLE_SECONDS} s: {} frames, {:.1} ms CPU ({:.2} ms each second), {:.1} MB private, processes of the app: {}",
        count(cx).saturating_sub(first),
        cpu.as_secs_f64() * 1000.0,
        cpu.as_secs_f64() * 1000.0 / IDLE_SECONDS as f64,
        frame::private_bytes() as f64 / 1_000_000.0,
        processes(),
    );
}

/// Wait until `ready` or `limit`. True when `ready` came.
async fn wait_for(cx: &mut AsyncApp, limit: Duration, ready: impl Fn(&App) -> bool) -> bool {
    let start = Instant::now();
    loop {
        if cx.update(|cx| ready(cx)) {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
    }
}

/// The count of the processes of the app: this process and each process below it.
fn processes() -> usize {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    // SAFETY: a snapshot of the processes; the handle is closed below.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return 1;
    };
    let mut pairs = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry` has its size set and lives for the calls; `snapshot` is open.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    // SAFETY: the snapshot of `CreateToolhelp32Snapshot`, closed once.
    let _ = unsafe { CloseHandle(snapshot) };
    descendants(std::process::id(), &pairs) + 1
}

/// The count of the processes below `root` in the pairs (process, parent).
fn descendants(root: u32, pairs: &[(u32, u32)]) -> usize {
    let mut found = vec![root];
    let mut index = 0;
    while index < found.len() {
        let parent = found[index];
        for &(child, of) in pairs {
            // A process ID of 0 and a parent that is its own child (a reused ID) do not count.
            if of == parent && child != 0 && child != parent && !found.contains(&child) {
                found.push(child);
            }
        }
        index += 1;
    }
    found.len() - 1
}

/// The errors and the warnings that the run logged.
#[derive(Clone, Default)]
struct Counter {
    errors: Arc<AtomicU64>,
    warnings: Arc<AtomicU64>,
    messages: Arc<Mutex<Vec<String>>>,
}

/// A place in the log of [`Counter`].
#[derive(Clone, Copy)]
struct Mark {
    errors: u64,
    warnings: u64,
    messages: usize,
}

/// The errors and the warnings after a [`Mark`].
struct Logged {
    errors: u64,
    warnings: u64,
    messages: Vec<String>,
}

impl Counter {
    fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    fn mark(&self) -> Mark {
        Mark {
            errors: self.errors(),
            warnings: self.warnings.load(Ordering::Relaxed),
            messages: self.lock().len(),
        }
    }

    fn since(&self, mark: Mark) -> Logged {
        Logged {
            errors: self.errors() - mark.errors,
            warnings: self.warnings.load(Ordering::Relaxed) - mark.warnings,
            messages: self.lock()[mark.messages..].to_vec(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.messages
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

impl<S: tracing::Subscriber> Layer<S> for Counter {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let level = *event.metadata().level();
        let counter = match level {
            tracing::Level::ERROR => &self.errors,
            tracing::Level::WARN => &self.warnings,
            _ => return,
        };
        let mut message = Message(String::new());
        event.record(&mut message);
        // The lines of the smoke run itself are no error of the app.
        if message.0.starts_with("smoke: ") {
            return;
        }
        counter.fetch_add(1, Ordering::Relaxed);
        self.lock().push(format!(
            "{level} {}: {}",
            event.metadata().target(),
            message.0
        ));
    }
}

/// The text of the field `message` of an event.
struct Message(String);

impl tracing::field::Visit for Message {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processes_of_the_app_are_this_one_and_each_one_below_it() {
        // 10 is the app; 11 and 12 are its children, 13 a child of 12; 20 and 21 are not its.
        let pairs = [
            (10, 1),
            (11, 10),
            (12, 10),
            (13, 12),
            (20, 1),
            (21, 20),
            (0, 0),
        ];
        assert_eq!(descendants(10, &pairs), 3);
        assert_eq!(descendants(13, &pairs), 0);
        // A reused ID: a process whose parent ID is its own ID counts once.
        assert_eq!(descendants(30, &[(30, 30), (31, 30)]), 1);
    }

    #[test]
    fn the_exit_codes_of_the_smoke_run() {
        assert_eq!(SmokeEnd::Pass as i32, 0);
        assert!(
            [
                SmokeEnd::NoStart,
                SmokeEnd::Screen,
                SmokeEnd::Errors,
                SmokeEnd::Timeout
            ]
            .iter()
            .all(|end| *end as i32 > 0)
        );
    }
}
