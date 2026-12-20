//! `fn8-ui.exe --smoke`: the release check of the app on a profile of this PC, with no window
//! that shows (WP-GP25, WP-GP25F).
//!
//! It starts the window through the start path of the app ([`super::open_app_window`]: the
//! root `Opening`, the backend and the font list on the background executor, then the screen
//! of [`super::start_route`] and the first page), but hidden: never shown, never activated, so
//! no taskbar button and no focus change. It checks the first page, reads the Library and
//! Settings as a start does, and draws at least [`MIN_FRAMES`] frames of each screen: Setup on
//! a first run (a profile with no config; it presses nothing there), the Library, the editor on
//! the newest clip of the list `Clips` (when there is one), and Settings. It writes 1 line for
//! each step to `fn8-smoke.log` in the log folder of fn8 (`FN8_LOG_DIR` when set), a new file at
//! each run, then ends by itself: exit code 0, or a code above 0 with the reason in the log
//! ([`SmokeEnd`]).
//!
//! The profile is the environment of the process ([`paths`]): `APPDATA` (the config),
//! `LOCALAPPDATA` (the library with the edits and the transcripts, the thumbnails, the voices,
//! the speech models, and the log when `FN8_LOG_DIR` is not set) and `USERPROFILE` (the clip
//! folder when the config names none). The first line of the log names the config file and the
//! library file. A release check runs on scratch folders, not on the profile of the user.
//!
//! The flags of a start: `--updated <version>` (the first page is Settings > App with the
//! snackbar `Updated · <version>`; a first run shows Setup and no snackbar) and
//! `--screen library|settings`.
//!
//! The smoke run asks no recorder. Its backend has a pipe that no recorder has ([`pipe`]):
//! no status, no event and no order of the tray reaches it, so it starts no PC check, no job
//! and no recorder, sends no `Quit`, and never shows its window; and it never takes the 1 client
//! place of the pipe from an open app of the user.
//!
//! What it does not do: it claims no single instance (an open app of the user stays as it is),
//! presses nothing, changes no setting (a change of the config file fails the run) and no clip,
//! opens no microphone (its mic meter has no device) and no sound output (a quiet model decodes
//! no sound), and shows no message box (it only logs). Like each start of the app, the folder
//! scan adds the clips of the folder that the library does not know yet, and the thumbnail
//! worker makes the missing pictures of the clip cards.
//!
//! Not covered by the smoke run: the start jobs of a real model (`Startup::Real`: the PC check
//! at the start and at a game start, the update check at the start and each hour, the automatic
//! subtitles jobs of a closed app and of a saved clip, the microphone watch), the start of the
//! recorder when its pipe is absent, the single-instance claim and the bring-to-front of a
//! second start, the orders of the tray (`ShowWindow`, `Exit`), and a visible window (its show,
//! its focus, its taskbar button).
//!
//! With `--stats` it also measures the window while it is idle: the Library for
//! [`IDLE_SECONDS`] s with a paint message each 16 ms and no change, then the frames, the CPU
//! time, the private memory and the count of the processes of the app.
//!
//! The run ends within [`TIME_LIMIT`], the sum of the limits of its steps: a watch thread ends
//! the process with [`SmokeEnd::Timeout`] after it.

use std::cell::Cell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use fn8_ui::mic_level::MicWatch;
use fn8_ui::{AppState, BackendError, ClipFilter, ClipList, LibraryClip, RealBackend, RealPaths};
use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, Point, QuitMode, WindowBounds, WindowHandle,
    WindowOptions, px, size,
};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use super::{
    AppEnd, AppView, Launch, Route, ScreenId, StartError, frame, init, open_app_window, start_route,
};
use crate::model::{AppModel, Startup};
use crate::{icons, kit};

/// The frames that each screen must draw.
pub const MIN_FRAMES: u64 = 10;
/// The seconds of the idle measure of `--stats`.
pub const IDLE_SECONDS: u64 = 10;
/// The seconds of the longest wait of a step.
const STEP_SECONDS: u64 = 5;
/// The longest wait of a step: the config, the first page, the draw of a screen.
const STEP_LIMIT: Duration = Duration::from_secs(STEP_SECONDS);
/// The steps with the limit [`STEP_LIMIT`]: the config, the first page, Setup, the Library, the
/// editor, Settings and the Library of `--stats`.
const STEPS: u64 = 7;
/// The seconds for the open of the backend and the 2 reads of the clip list, which have no
/// limit of their own.
const OPEN_SECONDS: u64 = 5;
/// The time after which the watch thread ends the run: the sum of the limits of the steps
/// (50 s). A smoke run is a hidden GPU run, and each GPU run stays under 60 s.
pub const TIME_LIMIT: Duration =
    Duration::from_secs(STEPS * STEP_SECONDS + IDLE_SECONDS + OPEN_SECONDS);
const _: () = assert!(TIME_LIMIT.as_secs() <= 55);
/// The file of the log of the smoke run, in the log folder of fn8.
pub const LOG_FILE: &str = "fn8-smoke.log";
/// The size of the hidden window in device pixels: the size of a first start.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// The time that the editor gets to open its clip before its frames count.
const EDITOR_OPEN: Duration = Duration::from_millis(1500);
/// The time between 2 paint messages: a vertical blank of a 60 Hz screen.
const PAINT_EVERY: Duration = Duration::from_millis(16);

/// How a smoke run ends: its exit code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmokeEnd {
    /// Each step worked: exit code 0.
    Pass = 0,
    /// The profile, the backend, the log or the window did not open: exit code 1.
    NoStart = 1,
    /// The first page or a screen did not show, a screen drew fewer than [`MIN_FRAMES`]
    /// frames, a recorder status arrived, or the config file changed: exit code 2.
    Screen = 2,
    /// The app wrote an error to the log during the run: exit code 3.
    Errors = 3,
    /// The run did not end within [`TIME_LIMIT`]: exit code 4.
    Timeout = 4,
}

/// The pipe of the backend of the smoke run: `fn8-smoke-<process id>`, a name that no recorder
/// has (the recorder of a user listens on `fn8-<user>`).
pub fn pipe() -> String {
    format!("fn8-smoke-{}", std::process::id())
}

/// The paths of the smoke run: the profile of the environment ([`RealPaths::from_env`]) with
/// the pipe of [`pipe`].
pub fn paths() -> Result<RealPaths, BackendError> {
    Ok(RealPaths {
        pipe: pipe(),
        ..RealPaths::from_env()?
    })
}

/// The launch of the smoke run: never the demo. The smoke run has a quiet model on the REAL
/// backend of the profile, and the window of the demo writes its sample data (the sample voices
/// of `show_demo_samples`) into that backend.
pub fn quiet_launch(launch: Launch) -> Launch {
    Launch {
        demo: false,
        ..launch
    }
}

/// Run the smoke check of `launch` (its flags and `--stats`) and return its exit code.
pub fn run(launch: Launch) -> i32 {
    let launch = quiet_launch(launch);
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
    let version = env!("CARGO_PKG_VERSION");
    let paths = match paths() {
        Ok(paths) => paths,
        Err(error) => {
            tracing::error!("smoke: fn8-ui {version} starts: FAIL: no profile: {error}");
            return SmokeEnd::NoStart as i32;
        }
    };
    tracing::info!(
        "smoke: fn8-ui {version} starts: config {}, library {}, log {}",
        paths.config.display(),
        paths.library_db.display(),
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
            end_process(SmokeEnd::Timeout);
        })
        .ok();

    let config = paths.config.clone();
    let config_before = stamp(&config);
    let end = Rc::new(AppEnd::default());
    let result = Rc::new(Cell::new(SmokeEnd::NoStart));
    let (run_end, keep) = (Rc::clone(&end), Rc::clone(&result));
    gpui_platform::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            kit::init(cx);
            init(cx);
            run_end.end_at_quit(cx);
            cx.spawn(async move |cx| {
                keep.set(steps(launch, paths, &counter, &run_end, cx).await);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    // The end of each start, once (the quit of GPUI ran it): the config and the edits that
    // wait (none: the smoke run changes nothing), then the export queue stops (it has no job)
    // and the meter stays closed.
    end.end();
    let mut end = result.get();
    if stamp(&config) != config_before {
        tracing::error!("smoke: FAIL: the run changed the config file");
        if end == SmokeEnd::Pass {
            end = SmokeEnd::Screen;
        }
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

/// End this process at once with the code of `end`. `TerminateProcess` runs no exit code of a
/// DLL, so a thread that hangs with the loader lock cannot block it (`std::process::exit`
/// would wait for that lock).
fn end_process(end: SmokeEnd) -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};

    // SAFETY: the pseudo handle of this process, which needs no close.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), end as u32) };
    std::process::exit(end as i32)
}

/// The size and the time of the last change of the file at `path`, or `None` when it does not
/// exist.
fn stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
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

/// The options of the hidden window: the size of a first start, never shown, never focused,
/// and no title, so a second start of the app never finds it.
fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: Point::default(),
            size: size(px(WIDTH as f32), px(HEIGHT as f32)),
        })),
        show: false,
        focus: false,
        titlebar: None,
        ..Default::default()
    }
}

/// The steps of the run on the thread of the window. Returns how the run ends.
async fn steps(
    launch: Launch,
    paths: RealPaths,
    counter: &Counter,
    end: &Rc<AppEnd>,
    cx: &mut AsyncApp,
) -> SmokeEnd {
    let updated = launch.flags.updated.clone();
    // The backend of `paths` with its own pipe: no `fn8_ui::open_backend`, which starts the
    // recorder when its pipe is absent.
    let open = move || {
        let backend =
            RealBackend::new(paths, Arc::new(fn8_ui::RecycleBin)).map_err(|e| e.to_string())?;
        // The mic meter of the smoke run has no device: it never opens a microphone.
        let app = AppState::with_mic(Arc::new(backend), updated, |_emit| {
            MicWatch::new(Box::new(|_, _| {
                Err("no microphone in the smoke run".to_owned())
            }))
        });
        let first = app.is_first_run().map_err(|e| e.to_string())?;
        Ok((app, first))
    };
    // A quiet model: no PC check, no update check, no automatic subtitles job of a closed app,
    // no recorder start, and no sound output in the editor.
    let opened = cx
        .update(|cx| open_app_window(&launch, window_options(), Startup::Quiet, open, end, cx))
        .await;
    let window = match opened {
        Ok(window) => window,
        Err(StartError::Backend(error)) => {
            tracing::error!("smoke: FAIL: the backend did not open: {error}");
            return SmokeEnd::NoStart;
        }
        Err(StartError::Window(error)) => {
            tracing::error!("smoke: FAIL: the hidden window did not open: {error}");
            return SmokeEnd::NoStart;
        }
    };
    match screens(&launch, &window, counter, cx).await {
        Ok(()) if counter.errors() > 0 => SmokeEnd::Errors,
        Ok(()) => SmokeEnd::Pass,
        Err(end) => end,
    }
}

/// Check the first page and each screen in the hidden window.
async fn screens(
    launch: &Launch,
    window: &WindowHandle<AppView>,
    counter: &Counter,
    cx: &mut AsyncApp,
) -> Result<(), SmokeEnd> {
    let any: AnyWindowHandle = (*window).into();
    if frame::size_hidden_windows(WIDTH, HEIGHT) != 1 {
        tracing::warn!("smoke: the hidden window kept its size");
    }
    let (model, demo) = window
        .update(cx, |view, _, _| (view.model().clone(), view.demo()))
        .map_err(|_| SmokeEnd::NoStart)?;
    if demo {
        // The demo writes its sample data into the backend: never on a real profile.
        tracing::error!("smoke: FAIL: the window is the window of the demo");
        return Err(SmokeEnd::NoStart);
    }
    let facts = cx.update(|cx| {
        model
            .read(cx)
            .call(cx, |app| (app.app_info(), app.is_first_run()))
    });
    let (info, first) = facts.await;
    let first = match first {
        Ok(first) => first,
        Err(error) => {
            tracing::error!("smoke: FAIL: the first run is not known: {error}");
            return Err(SmokeEnd::Screen);
        }
    };
    tracing::info!(
        "smoke: app {} ({}), {}",
        info.version,
        info.sha.as_deref().unwrap_or("no sha"),
        if first {
            "no config: a first run"
        } else {
            "config found"
        }
    );

    // 1. The config, as the first page of a start reads it.
    let waited = wait_for(cx, STEP_LIMIT, |cx| model.read(cx).config(cx).is_some()).await;
    if !waited {
        tracing::error!("smoke: FAIL: the config did not load within {STEP_SECONDS} s");
        return Err(SmokeEnd::Screen);
    }
    // 2. The first page.
    let mut failed = !first_page(launch, first, window, cx).await;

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

    // 3. Setup on a first run: the screen of the start. The run presses nothing there.
    if first {
        let mark = counter.mark();
        let drawn = draw(window, any, MIN_FRAMES, Duration::ZERO, cx).await;
        failed |= !report(
            window,
            ScreenId::Setup,
            "the first run, no config",
            drawn,
            counter.since(mark),
            cx,
        );
    }

    // 4. The Library.
    failed |= !no_recorder(&model, cx);
    let mark = counter.mark();
    navigate(window, Route::Library, cx);
    let drawn = draw(window, any, MIN_FRAMES, Duration::ZERO, cx).await;
    failed |= !report(
        window,
        ScreenId::Library,
        &format!(
            "{} clips ({} in Clips, {} in Highlights), the smoke run asks no recorder",
            all.len(),
            listed.len(),
            all.len() - listed.len()
        ),
        drawn,
        counter.since(mark),
        cx,
    );

    // 5. The editor on the newest clip of the list `Clips`.
    match listed.first() {
        Some(clip) => {
            let mark = counter.mark();
            let route = Route::Editor {
                path: clip.path.clone(),
            };
            navigate(window, route, cx);
            let drawn = draw(window, any, MIN_FRAMES, EDITOR_OPEN, cx).await;
            failed |= !report(
                window,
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

    // 6. Settings, on the section that a start opens.
    let mark = counter.mark();
    navigate(window, Route::settings(None), cx);
    let drawn = draw(window, any, MIN_FRAMES, Duration::ZERO, cx).await;
    failed |= !report(
        window,
        ScreenId::Settings,
        "the config read",
        drawn,
        counter.since(mark),
        cx,
    );

    // 7. `--stats`: the Library while it is idle.
    if launch.stats {
        navigate(window, Route::Library, cx);
        let _ = draw(window, any, 1, Duration::from_secs(1), cx).await;
        idle(window, cx).await;
    }
    failed |= !no_recorder(&model, cx);
    if failed {
        Err(SmokeEnd::Screen)
    } else {
        Ok(())
    }
}

/// The first page of the start, as the old app chose it (`App.svelte` lines 128 to 133): Setup
/// on a first run (no `Updated` snackbar then), else Settings > App with the snackbar
/// `Updated · <version>` after `--updated <version>`, else the route of [`start_route`]
/// (`--screen`, else the Library). True when the window shows it within [`STEP_LIMIT`]; else a
/// line with the reason.
async fn first_page(
    launch: &Launch,
    first: bool,
    window: &WindowHandle<AppView>,
    cx: &mut AsyncApp,
) -> bool {
    let updated = launch.flags.updated.as_deref().filter(|_| !first);
    let route = if updated.is_some() {
        Route::settings(Some("app"))
    } else {
        start_route(launch, first)
    };
    let snack = updated.map(|version| format!("Updated · {version}"));
    let shown = |cx: &App| {
        window
            .read(cx)
            .map(|view| {
                let snack = view
                    .model()
                    .read(cx)
                    .snack(cx)
                    .map(|snack| snack.text.to_string());
                (view.route().clone(), snack)
            })
            .ok()
    };
    let wanted = |(shown_route, shown_snack): &(Route, Option<String>)| {
        *shown_route == route
            && match &snack {
                Some(snack) => shown_snack.as_ref() == Some(snack),
                None => !shown_snack
                    .as_deref()
                    .is_some_and(|text| text.starts_with("Updated")),
            }
    };
    let ok = wait_for(cx, STEP_LIMIT, |cx| shown(cx).as_ref().is_some_and(wanted)).await;
    let (shown_route, shown_snack) = cx.update(|cx| shown(cx)).unwrap_or((Route::Library, None));
    let page = |route: &Route, snack: Option<&str>| {
        let mut text = format!("{route:?}");
        if let Some(snack) = snack {
            let _ = write!(text, ", snackbar `{snack}`");
        }
        text
    };
    if ok {
        tracing::info!(
            "smoke: first page OK: {}",
            page(&shown_route, shown_snack.as_deref())
        );
    } else {
        tracing::error!(
            "smoke: first page FAIL: expected {}; the window shows {}",
            page(&route, snack.as_deref()),
            page(&shown_route, shown_snack.as_deref())
        );
    }
    ok
}

/// True while no recorder status reached the model: the smoke run asks no recorder ([`pipe`]).
/// Else a line with the status.
fn no_recorder(model: &gpui::Entity<AppModel>, cx: &mut AsyncApp) -> bool {
    let status = cx.update(|cx| model.read(cx).status(cx).flatten().cloned());
    match status {
        None => true,
        Some(status) => {
            tracing::error!(
                "smoke: FAIL: a recorder status arrived: {} {:?}",
                status.version,
                status.state
            );
            false
        }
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

    #[test]
    fn the_smoke_run_is_never_the_demo() {
        let launch = quiet_launch(Launch {
            demo: true,
            stats: true,
            flags: fn8_ui::Flags::parse(["--updated".to_owned(), "0.1.999".to_owned()].into_iter()),
        });
        assert!(
            !launch.demo,
            "the demo writes its samples into the real backend"
        );
        assert!(launch.stats);
        assert_eq!(launch.flags.updated.as_deref(), Some("0.1.999"));
    }

    #[test]
    fn the_smoke_run_has_a_pipe_of_its_own_and_the_profile_of_the_environment() {
        let smoke = paths().expect("the profile of the environment");
        let user = RealPaths::from_env().expect("the profile of the environment");
        assert_ne!(
            smoke.pipe, user.pipe,
            "the pipe of the recorder of the user"
        );
        assert!(
            smoke.pipe.ends_with(&format!("-{}", std::process::id())),
            "the pipe carries the process id: {}",
            smoke.pipe
        );
        assert_eq!(smoke.config, user.config);
        assert_eq!(smoke.library_db, user.library_db);
        assert_eq!(smoke.default_clip_folder, user.default_clip_folder);
    }

    #[test]
    fn the_time_limit_holds_each_step_at_its_limit_and_stays_under_55_s() {
        // Each wait at its limit (the editor waits the longer of its open and the step limit),
        // the idle seconds of `--stats`, and the open of the backend with the 2 clip lists.
        let worst = STEP_LIMIT * 6
            + EDITOR_OPEN.max(STEP_LIMIT)
            + Duration::from_secs(IDLE_SECONDS + OPEN_SECONDS);
        assert!(TIME_LIMIT >= worst, "{TIME_LIMIT:?} < {worst:?}");
        assert!(TIME_LIMIT <= Duration::from_secs(55), "{TIME_LIMIT:?}");
    }
}
