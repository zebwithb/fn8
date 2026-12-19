//! The window of the app: the top bar, the screen, the status bar, the Keys list, the queue,
//! the snackbar and the change between the screens.
//!
//! # How a screen joins
//!
//! A screen is a GPUI view in its own file under `src/screens/` that implements [`Screen`]. Its
//! entry ([`ScreenEntry::of`]) is 1 line of [`SCREENS`]; WP-GP0F made each entry and each file,
//! so a screen package edits only its own files. A [`Route`] names a screen and its argument;
//! [`AppView::navigate`] opens it. The shell keeps 1 view for each screen: going back to a
//! screen keeps its scroll position, its selection, its search and its picture cache.
//!
//! The shell draws the parts that each screen shares: the top bar ([`TopBar`]), the status bar
//! ([`StatusBar`]) with the word of the screen ([`ScreenEntry::mode`]) and its data
//! ([`AppView::set_status_data`]), the Keys list of the screen ([`ScreenEntry::keys`]), the
//! list of the export queue ([`queue::QueuePopup`]) and the snackbar.
//!
//! # The keys
//!
//! Ctrl+1 (the Library), Ctrl+, (Settings), `?` (the Keys list), `Q` (the queue) and Esc (close
//! the Keys list). The plain keys skip a text input; no key of the shell reaches a
//! [`kit::KEY_CAPTURE`] control (a menu, a key recorder). The first run has none of them.

mod frame;
pub mod queue;
mod status_bar;
mod top_bar;

pub use frame::{paint_hidden_windows, process_cpu_time, size_hidden_windows};
pub use status_bar::{QueueView, StatusBar};
pub use top_bar::{TopBar, modes};

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use fn8_types::ipc::Screen as IpcScreen;
use fn8_ui::{AppEvent, AppState, CloseAction};
use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement as _, Render, SharedString, StyleRefinement, Styled as _,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div,
    prelude::FluentBuilder as _, px, size,
};

use crate::icons::IconName;
use crate::kit::{self, KeysList, SnackbarView};
use crate::model::{AppModel, PartKind, Snack, Startup, quiet_app};
use crate::screens;
use crate::theme::{self, Theme};

actions!(
    fn8_shell,
    [
        /// Ctrl+1: the Library.
        GoLibrary,
        /// Ctrl+,: Settings, on the section that was open last.
        GoSettings,
        /// `?`: open or close the Keys list.
        ToggleKeys,
        /// `Q`: open or close the export queue.
        ToggleQueue,
        /// Esc: close the Keys list.
        CloseKeys,
    ]
);

/// The screens of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenId {
    /// The Library (`#/library`).
    Library,
    /// The editor of 1 clip (`#/editor/<path>`).
    Editor,
    /// Settings (`#/settings/<section>`).
    Settings,
    /// The first run (`#/setup/<step>`).
    Setup,
    /// The gallery of the kit: only `fn8-app.exe --demo` has it.
    Kit,
}

/// A screen and its argument (the routes of `ui/src/App.svelte`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// The Library.
    Library,
    /// The editor of the clip at `path`.
    Editor {
        /// The clip.
        path: PathBuf,
    },
    /// Settings on `section` (its slug, for example `pc-check`; `None`: the section that was
    /// open last). `test`: start the test of the save key; `change`: start the change of the
    /// save key (the tray of the recorder asks for both).
    Settings {
        /// The slug of the section.
        section: Option<SharedString>,
        /// Start the test of the save key.
        test: bool,
        /// Start the change of the save key.
        change: bool,
    },
    /// The first run on step 1, 2 or 3.
    Setup {
        /// The step.
        step: u8,
    },
    /// The gallery of the kit (`--demo`).
    Kit,
}

impl Route {
    /// The screen of the route.
    pub fn screen(&self) -> ScreenId {
        match self {
            Route::Library => ScreenId::Library,
            Route::Editor { .. } => ScreenId::Editor,
            Route::Settings { .. } => ScreenId::Settings,
            Route::Setup { .. } => ScreenId::Setup,
            Route::Kit => ScreenId::Kit,
        }
    }

    /// Settings on the section `slug` (`None`: the section that was open last).
    pub fn settings(slug: Option<&str>) -> Route {
        Route::Settings {
            section: slug.map(|slug| SharedString::from(slug.to_owned())),
            test: false,
            change: false,
        }
    }

    /// The route of the tab of `screen` (the default of the screen).
    pub fn of(screen: ScreenId) -> Route {
        match screen {
            ScreenId::Library => Route::Library,
            ScreenId::Editor => Route::Editor {
                path: PathBuf::new(),
            },
            ScreenId::Settings => Route::settings(None),
            ScreenId::Setup => Route::Setup { step: 1 },
            ScreenId::Kit => Route::Kit,
        }
    }
}

impl From<IpcScreen> for Route {
    fn from(screen: IpcScreen) -> Self {
        match screen {
            IpcScreen::Library => Route::Library,
            IpcScreen::Settings => Route::settings(None),
        }
    }
}

/// A screen of the app: a view that the shell builds once and keeps.
pub trait Screen: Render + Sized {
    /// The view of the screen.
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;

    /// The shell opens the screen with `route` (each time, also the first). The default does
    /// nothing. It must not update the [`AppView`]: the shell is in its own update.
    fn open(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (route, window, cx);
    }
}

/// Builds the view of a screen.
type BuildScreen = fn(&Entity<AppModel>, &Entity<AppView>, &mut Window, &mut App) -> AnyView;
/// Opens the view of a screen with a route.
type OpenScreen = fn(&AnyView, &Route, &mut Window, &mut App);

/// One screen of the app.
#[derive(Clone, Copy)]
pub struct ScreenEntry {
    /// The screen.
    pub id: ScreenId,
    /// The word of its tab in the top bar, or `None` (the editor, the first run).
    pub tab: Option<&'static str>,
    /// The key of the tab for its tooltip, for example `Ctrl+,`.
    pub key_hint: Option<&'static str>,
    /// The word of the screen in the status bar, for example `Settings`.
    pub mode: &'static str,
    /// The keys of the Keys list: (key, action). Empty: no Queue and no Keys button.
    pub keys: &'static [(&'static str, &'static str)],
    /// Only `--demo` has the screen.
    pub demo_only: bool,
    build: BuildScreen,
    open: OpenScreen,
}

impl ScreenEntry {
    /// The entry of the screen view `V`.
    pub const fn of<V: Screen>(
        id: ScreenId,
        tab: Option<&'static str>,
        key_hint: Option<&'static str>,
        mode: &'static str,
        keys: &'static [(&'static str, &'static str)],
    ) -> Self {
        Self {
            id,
            tab,
            key_hint,
            mode,
            keys,
            demo_only: false,
            build: build_screen::<V>,
            open: open_screen::<V>,
        }
    }

    /// Only `--demo` has the screen.
    pub const fn demo_only(mut self) -> Self {
        self.demo_only = true;
        self
    }
}

fn build_screen<V: Screen>(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let (model, app) = (model.clone(), app.clone());
    cx.new(|cx| V::new(model, app, window, cx)).into()
}

fn open_screen<V: Screen>(view: &AnyView, route: &Route, window: &mut Window, cx: &mut App) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.open(route, window, cx));
    }
}

/// The screens of the app, in the order of the tabs. Each line is 1 screen.
pub const SCREENS: &[ScreenEntry] = &[
    screens::library::ENTRY,
    screens::settings::ENTRY,
    screens::editor::ENTRY,
    screens::first_run::ENTRY,
    crate::gallery::ENTRY,
];

/// The entry of `screen`.
pub fn entry(screen: ScreenId) -> &'static ScreenEntry {
    SCREENS
        .iter()
        .find(|entry| entry.id == screen)
        .unwrap_or(&SCREENS[0])
}

/// The global keys of the shell: Ctrl+1, Ctrl+,, `?`, `Q` and Esc.
pub fn init(cx: &mut App) {
    let free = Some("Fn8 && !KeyCapture");
    let plain = Some("Fn8 && !TextInput && !KeyCapture");
    cx.bind_keys([
        KeyBinding::new("ctrl-1", GoLibrary, free),
        KeyBinding::new("ctrl-,", GoSettings, free),
        KeyBinding::new("shift-/", ToggleKeys, plain),
        KeyBinding::new("q", ToggleQueue, plain),
        KeyBinding::new("escape", CloseKeys, free),
    ]);
}

/// The root view of the window.
pub struct AppView {
    model: Entity<AppModel>,
    route: Route,
    demo: bool,
    views: HashMap<ScreenId, AnyView>,
    last_settings: Option<SharedString>,
    status_data: HashMap<ScreenId, SharedString>,
    keys: HashMap<ScreenId, Vec<(SharedString, SharedString)>>,
    top_bar: Entity<TopBar>,
    status_bar: Entity<StatusBar>,
    snackbar: Entity<SnackbarView>,
    queue: Option<AnyView>,
    frames: u64,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    /// The window of `model` on `route`. `demo`: the app of `--demo` (the tab `Kit`).
    pub fn new(
        model: Entity<AppModel>,
        route: Route,
        demo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let this = cx.entity().downgrade();
        let top_bar = cx.new(|cx| TopBar::new(model.clone(), this.clone(), demo, cx));
        let status_bar = cx.new(|cx| StatusBar::new(model.clone(), cx));
        let snackbar = cx.new(|cx| SnackbarView::new(model.clone(), window, cx));
        let subscriptions = vec![
            AppModel::observe(&model, PartKind::Popups, cx, |_, cx| cx.notify()),
            AppModel::observe_in(
                &model,
                PartKind::Config,
                window,
                cx,
                |this: &mut Self, window, cx| {
                    let config = this.model.read(cx).config(cx).cloned();
                    frame::follow_reduced_motion(config.as_ref(), cx);
                    this.follow_theme(window, cx);
                },
            ),
            cx.observe_window_appearance(window, |this, window, cx| {
                this.follow_theme(window, cx);
            }),
            cx.subscribe_in(&model, window, |this, _, event: &AppEvent, window, cx| {
                this.window_order(event, window, cx);
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.model.read(cx).window_focused();
                    let config = this.model.read(cx).config(cx).cloned();
                    frame::follow_reduced_motion(config.as_ref(), cx);
                }
            }),
            window.observe_window_visibility({
                let model = model.clone();
                move |visibility, _, cx| model.read(cx).set_window_shown(visibility.is_visible())
            }),
        ];
        let close_model = model.clone();
        window.on_window_should_close(cx, move |window, cx| {
            let model = close_model.read(cx);
            match model.close_requested() {
                CloseAction::Exit => true,
                CloseAction::Hide => {
                    // Export jobs run or wait: the window hides and the app exits after them.
                    frame::hide(window);
                    model.window_hidden();
                    false
                }
            }
        });
        let mut view = Self {
            model,
            route: route.clone(),
            demo,
            views: HashMap::new(),
            last_settings: None,
            status_data: HashMap::new(),
            keys: HashMap::new(),
            top_bar,
            status_bar,
            snackbar,
            queue: None,
            frames: 0,
            _subscriptions: subscriptions,
        };
        view.follow_theme(window, cx);
        view.navigate(route, window, cx);
        view.first_page(window, cx);
        view
    }

    /// The model of the window.
    pub fn model(&self) -> &Entity<AppModel> {
        &self.model
    }

    /// The route of the open screen.
    pub fn route(&self) -> &Route {
        &self.route
    }

    /// The view of `screen`, once the shell built it (it keeps 1 view for each screen).
    pub fn screen_view(&self, screen: ScreenId) -> Option<&AnyView> {
        self.views.get(&screen)
    }

    /// The app of `--demo`.
    pub fn demo(&self) -> bool {
        self.demo
    }

    /// The count of frames that the window drew (the root view draws in each frame).
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Open `route`. An unknown or a demo screen outside `--demo` keeps the open one.
    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        let route = match route {
            Route::Settings {
                section: None,
                test,
                change,
            } => Route::Settings {
                section: self.last_settings.clone(),
                test,
                change,
            },
            route => route,
        };
        let entry = entry(route.screen());
        if entry.id != route.screen() || (entry.demo_only && !self.demo) {
            return;
        }
        if let Route::Settings {
            section: Some(section),
            ..
        } = &route
        {
            self.last_settings = Some(section.clone());
        }
        self.model.update(cx, |model, cx| model.close_popups(cx));
        let this = cx.entity();
        let view = match self.views.get(&entry.id) {
            Some(view) => view.clone(),
            None => {
                let view = (entry.build)(&self.model, &this, window, cx);
                self.views.insert(entry.id, view.clone());
                view
            }
        };
        (entry.open)(&view, &route, window, cx);
        self.route = route;
        let data = self.status_data.get(&entry.id).cloned();
        self.top_bar
            .update(cx, |bar, cx| bar.set_active(entry.id, cx));
        self.status_bar.update(cx, |bar, cx| {
            bar.set_screen(entry.mode, !entry.keys.is_empty(), data, cx);
        });
        cx.notify();
    }

    /// Keep the section of Settings that is open, for the next Ctrl+, (spec section 21.8).
    pub fn keep_settings_section(&mut self, section: SharedString) {
        self.last_settings = Some(section);
    }

    /// The data item of the status bar of `screen` (`None`: no data).
    pub fn set_status_data(
        &mut self,
        screen: ScreenId,
        data: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        match data.clone() {
            Some(data) => self.status_data.insert(screen, data),
            None => self.status_data.remove(&screen),
        };
        if self.route.screen() == screen {
            self.status_bar.update(cx, |bar, cx| bar.set_data(data, cx));
        }
    }

    /// The first page: the first run when it must show, else `Updated` after an update; and
    /// the first folder scan.
    fn first_page(&mut self, window: &Window, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, |app| {
            app.scan_library_once();
            (app.is_first_run().unwrap_or(false), app.take_updated())
        });
        cx.spawn_in(window, async move |this, cx| {
            let (first, updated) = task.await;
            this.update_in(cx, |view, window, cx| {
                if first && view.route.screen() != ScreenId::Setup {
                    view.navigate(Route::Setup { step: 1 }, window, cx);
                } else if let Some(version) = updated {
                    // fn8-update.exe started this window after an update.
                    view.navigate(Route::settings(Some("app")), window, cx);
                    view.model.update(cx, |model, cx| {
                        model.show_snack(
                            Snack::new(Some(IconName::Check), format!("Updated · {version}")),
                            cx,
                        );
                    });
                }
            })
            .ok();
        })
        .detach();
    }

    /// The theme of the config (`ui.theme`), with the appearance of Windows for `System`.
    fn follow_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setting = self
            .model
            .read(cx)
            .config(cx)
            .map(|config| config.ui.theme)
            .unwrap_or_default();
        let dark = Theme::is_dark(setting, window.appearance());
        if Theme::set(dark, cx) {
            frame::apply(window, dark);
            // Each cached part draws again in the new theme.
            window.refresh();
        }
    }

    /// An order of the app for the window: show it (and open a screen), hide it, exit.
    fn window_order(&mut self, event: &AppEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            AppEvent::ShowWindow { screen } => {
                if let Some(screen) = screen {
                    self.navigate(Route::from(*screen), window, cx);
                }
                frame::show(window);
            }
            AppEvent::HideWindow => frame::hide(window),
            AppEvent::Exit => cx.quit(),
            AppEvent::Ui(_) => {}
        }
    }

    /// The keys of the Keys list of `screen` while its state changes them (the Library with
    /// the list `Highlights`); `None`: the keys of its entry.
    pub fn set_keys(
        &mut self,
        screen: ScreenId,
        keys: Option<Vec<(SharedString, SharedString)>>,
        cx: &mut Context<Self>,
    ) {
        match keys {
            Some(keys) => self.keys.insert(screen, keys),
            None => self.keys.remove(&screen),
        };
        cx.notify();
    }

    /// The Keys list of the open screen.
    fn keys_list(&self) -> KeysList {
        let screen = self.route.screen();
        let items = match self.keys.get(&screen) {
            Some(keys) => keys.clone(),
            None => entry(screen)
                .keys
                .iter()
                .map(|(key, action)| ((*key).into(), (*action).into()))
                .collect(),
        };
        KeysList::new("keys-list", items)
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames += 1;
        let popups = self.model.read(cx).popups(cx);
        let setup = self.route.screen() == ScreenId::Setup;
        let screen = self.views.get(&self.route.screen()).cloned();
        if popups.queue && self.queue.is_none() {
            let model = self.model.clone();
            self.queue = Some(
                cx.new(|cx| queue::QueuePopup::new(model, window, cx))
                    .into(),
            );
        }
        let library = cx.entity();
        let settings = cx.entity();
        let keys_model = self.model.clone();
        let queue_model = self.model.clone();
        let close_model = self.model.clone();
        kit::root("app", window, cx)
            .on_action(move |_: &GoLibrary, window, cx| {
                library.update(cx, |app, cx| {
                    if app.route.screen() != ScreenId::Setup {
                        app.navigate(Route::Library, window, cx);
                    }
                });
            })
            .on_action(move |_: &GoSettings, window, cx| {
                settings.update(cx, |app, cx| {
                    if app.route.screen() != ScreenId::Setup {
                        app.navigate(Route::settings(None), window, cx);
                    }
                });
            })
            .when(!setup, |el| {
                el.on_action(move |_: &ToggleKeys, _, cx| {
                    keys_model.update(cx, |model, cx| model.toggle_keys(cx));
                })
                .on_action(move |_: &ToggleQueue, _, cx| {
                    queue_model.update(cx, |model, cx| model.toggle_queue(cx));
                })
            })
            .on_action(move |_: &CloseKeys, _, cx| {
                close_model.update(cx, |model, cx| {
                    if model.popups(cx).keys {
                        model.toggle_keys(cx);
                    } else {
                        cx.propagate();
                    }
                });
            })
            .child(
                AnyView::from(self.top_bar.clone()).cached(
                    StyleRefinement::default()
                        .flex_none()
                        .w_full()
                        .h(px(theme::size::TOPBAR_HEIGHT)),
                ),
            )
            .child(
                div()
                    .id("screen")
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .children(screen.map(|screen| {
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .child(screen.cached(StyleRefinement::default().size_full()))
                    }))
                    .child(
                        AnyView::from(self.status_bar.clone()).cached(
                            StyleRefinement::default()
                                .flex_none()
                                .w_full()
                                .h(px(theme::size::STATUSBAR_HEIGHT)),
                        ),
                    )
                    .when(popups.keys, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(theme::size::SPACE_2))
                                .bottom(px(theme::size::STATUSBAR_HEIGHT + theme::size::SPACE_2))
                                .child(self.keys_list()),
                        )
                    })
                    .when(popups.queue, |el| {
                        el.children(self.queue.clone().map(|queue| {
                            div()
                                .absolute()
                                .right(px(theme::size::SPACE_2))
                                .bottom(px(theme::size::STATUSBAR_HEIGHT + theme::size::SPACE_2))
                                .child(queue)
                        }))
                    })
                    .child(self.snackbar.clone()),
            )
    }
}

/// The options of the window: 1280 x 800 in the middle of the main screen, the title, the
/// title bar of Windows (its color follows the theme). The real app has the title `fn8`, which
/// a second start finds; the demo has `fn8 demo`, so a second start never finds it.
pub fn window_options(title: &'static str, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(800.0), px(500.0))),
        app_id: Some("fn8".into()),
        ..Default::default()
    }
}

/// The title of the window of the real app.
pub const TITLE: &str = "fn8";
/// The title of the window of `--demo`.
pub const DEMO_TITLE: &str = "fn8 demo";

/// How the program starts.
#[derive(Clone, Debug, Default)]
pub struct Launch {
    /// `--demo`: the mock backend with sample clips, the tab `Kit`, no recorder start and no
    /// file of the user.
    pub demo: bool,
    /// `--stats`: 1 log line each second with the frames drawn and the CPU time of the process.
    pub stats: bool,
    /// The flags of `fn8_ui`: `--updated <version>`, `--screen library|settings`.
    pub flags: fn8_ui::Flags,
}

/// The empty window while the backend opens: the background of the theme.
struct Opening;

impl Render for Opening {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        kit::root("opening", window, cx)
    }
}

/// The app of a launch, on the background executor: the mock app for `--demo`, else the real
/// backend (it starts the recorder when its pipe is absent).
fn open_app(launch: &Launch) -> Result<Arc<AppState>, String> {
    if launch.demo {
        return Ok(quiet_app(Arc::new(fn8_ui::MockBackend::new())));
    }
    let updated = launch.flags.updated.clone();
    let backend = fn8_ui::open_backend(updated.is_some()).map_err(|error| error.to_string())?;
    Ok(AppState::new(Arc::new(backend), updated))
}

/// Run the app until its window closes, then shut the app down: the window shows at once, the
/// backend and the font list load on the background executor, then the screen opens.
pub fn run(launch: Launch) {
    let opened: std::rc::Rc<std::cell::RefCell<Option<Arc<AppState>>>> = Default::default();
    let keep = std::rc::Rc::clone(&opened);
    gpui_platform::application()
        .with_assets(crate::icons::Assets)
        .run(move |cx: &mut App| {
            kit::init(cx);
            init(cx);
            let text_system = Arc::clone(cx.text_system());
            let font =
                cx.background_spawn(async move { theme::pick_font(&text_system.all_font_names()) });
            let app_launch = launch.clone();
            let app = cx.background_spawn(async move { open_app(&app_launch) });
            let title = if launch.demo { DEMO_TITLE } else { TITLE };
            let options = window_options(title, cx);
            let window = cx.open_window(options, |_, cx| cx.new(|_| Opening));
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
            let keep = std::rc::Rc::clone(&keep);
            cx.spawn(async move |cx| {
                let window = match window.await {
                    Ok(window) => window,
                    Err(error) => {
                        tracing::error!("cannot open the window: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let font = font.await;
                let app = app.await;
                cx.update(|cx| Theme::set_font(font, cx));
                let app = match app {
                    Ok(app) => app,
                    Err(error) => {
                        tracing::error!("cannot open the backend: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                *keep.borrow_mut() = Some(Arc::clone(&app));
                let route = start_route(&launch);
                let startup = if launch.demo {
                    Startup::Quiet
                } else {
                    Startup::Real
                };
                let view = cx.update_window(window.into(), |_, window, cx| {
                    let model = cx.new(|cx| AppModel::new(app, startup, cx));
                    window.replace_root(cx, |window, cx| {
                        AppView::new(model, route, launch.demo, window, cx)
                    })
                });
                if let (Ok(view), true) = (view, launch.stats) {
                    stats(view.downgrade(), cx).await;
                }
            })
            .detach();
        });
    if let Some(app) = opened.borrow_mut().take() {
        app.shutdown();
    }
}

/// The first route of a launch: `--screen`, else the Library.
fn start_route(launch: &Launch) -> Route {
    match launch.flags.screen {
        Some(screen) => Route::from(screen),
        None => Route::Library,
    }
}

/// `--stats`: each second, 1 log line with the frames that the window drew and the CPU time
/// of the process in that second. It ends with the window.
async fn stats(view: gpui::WeakEntity<AppView>, cx: &mut gpui::AsyncApp) {
    let mut frames = 0;
    let mut cpu = frame::process_cpu_time();
    loop {
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let Some(now) = cx.update(|cx| view.upgrade().map(|view| view.read(cx).frames())) else {
            return;
        };
        let cpu_now = frame::process_cpu_time();
        tracing::info!(
            "stats: {} frames, {:.1} ms CPU in 1 s",
            now - frames,
            cpu_now.saturating_sub(cpu).as_secs_f64() * 1000.0
        );
        frames = now;
        cpu = cpu_now;
    }
}
