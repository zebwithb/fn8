//! The window of the app: the top bar, the screen, the status bar, the Keys list, the queue,
//! the snackbar and the change between the screens.
//!
//! # How a screen joins
//!
//! A screen is a GPUI view in its own file under `src/screens/` that implements [`Screen`]. Its
//! entry ([`ScreenEntry::of`]) is 1 line of [`SCREENS`]; WP-GP0F made each entry and each file,
//! so a screen package edits only its own files. A [`Route`] names a screen and its argument;
//! [`AppView::navigate`] opens it. The shell keeps 1 view for each screen: going back to a
//! screen keeps its state (see "Kept views" below).
//!
//! The shell draws the parts that each screen shares: the top bar ([`TopBar`]), the status bar
//! ([`StatusBar`]) with the word of the screen ([`ScreenEntry::mode`]) and its data
//! ([`AppModel::set_screen_data`]), the Keys list of the screen ([`ScreenEntry::keys`], or
//! [`AppModel::set_screen_keys`]), the list of the export queue ([`queue::QueuePopup`]) and the
//! snackbar.
//!
//! # The focus and the keys of a screen
//!
//! The shell gives each screen a focus handle in [`Screen::new`]. The screen draws its root
//! with [`screen_root`]: the handle and the key context `Screen <name>`. Each time the screen
//! opens, the shell gives it the focus, so the keys reach the screen and the shell after a
//! change of the screen. The focus comes back to the screen when the focused control goes away
//! or turns off, and after a click in the top bar or the status bar, so the keys of the screen
//! never stop. A plain key of a screen (`F`, `Del`, Space, `J`) is an action with a binding
//! of [`screen_key`]: it reaches the screen only while no text input and no menu has the
//! focus and no popup of the shell is open ([`kit::POPUP`]), and a key that a focused control
//! takes ([`PRESS_KEYS`], [`CONTROL_KEYS`]) reaches the control, not the screen.
//!
//! The keys of the shell: Ctrl+1 (the Library), Ctrl+, (Settings), `?` (the Keys list), `Q`
//! (the queue) and Esc (close the Keys list or the queue). The plain keys skip a text input; no
//! key of the shell reaches a [`kit::KEY_CAPTURE`] control (a menu, a key recorder). The first
//! run has none of them.
//!
//! # Kept views
//!
//! The view of a screen lives as long as the window. The state that GPUI keeps for an element
//! (`use_keyed_state`: the scroll position of a [`kit::ScrollArea`] with no `.track(..)`, the
//! open menu, the state of a grid with no handle) ends when the screen is not drawn. So a
//! screen keeps each scroll handle that must outlive a change of the screen in its view
//! (`ScrollArea::track`, `VirtualGrid::track`). A screen is a cached view: a notify of an
//! entity that is no view does not draw it again; observe that entity in the screen.
//!
//! # What a screen must not do in `new` and `open`
//!
//! Both run inside an update of the [`AppView`]: a read or an update of the app view there
//! panics. Set the status data and the keys through the model, and defer a navigation
//! (`cx.defer`).
//!
//! # Navigation from a screen
//!
//! [`AppView::navigate`] opens its route at the end of the current effect cycle
//! (`Context::defer_in`). A handler of a screen (a key, a click) runs inside an update of the
//! view of that screen, and the leave and the open of a route update that view again: so a
//! screen calls `navigate` from its own handler, and the route changes when the handler
//! returned.

mod frame;
pub mod queue;
pub mod smoke;
mod status_bar;
mod top_bar;

pub use frame::{paint_hidden_windows, pin_windows_motion, process_cpu_time, size_hidden_windows};
pub use status_bar::{QueueView, StatusBar};
pub use top_bar::{TopBar, modes};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fn8_types::ipc::Screen as IpcScreen;
use fn8_ui::{AppEvent, AppState, CloseAction};
use fn8_view::motion::MotionToken;
use gpui::{
    AnimationExt as _, AnyElement, AnyView, AnyWindowHandle, App, AppContext as _, Bounds, Context,
    Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement,
    KeyBinding, KeyContext, MouseButton, ParentElement as _, Render, SharedString, Stateful,
    StyleRefinement, Styled as _, Subscription, Task, TitlebarOptions, Window, WindowBounds,
    WindowOptions, actions, div, prelude::FluentBuilder as _, px, size,
};

use crate::icons::IconName;
use crate::kit::{self, KeysList, SnackbarView};
use crate::model::{AppModel, ConfigFlush, PartKind, Snack, Startup, quiet_app};
use crate::screens;
use crate::screens::editor::state::EditsFlush;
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
    /// save key (the tray of the recorder and a PC check finding ask for them). Settings gives
    /// them to the section once ([`crate::screens::settings::Section::order`]).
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
    /// The view of the screen. `focus`: the focus handle of the screen; draw the root with
    /// [`screen_root`]. It runs inside an update of the [`AppView`]: do not read or update
    /// `app` here.
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;

    /// The shell opens the screen with `route` (each time, also the first). The default does
    /// nothing. It must not read or update the [`AppView`]: the shell is in its own update.
    fn open(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (route, window, cx);
    }

    /// The user left the screen for another one: stop what runs only while it shows (a
    /// player, a mic meter). The default does nothing. The same rule as [`Screen::open`].
    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (window, cx);
    }

    /// The key bindings of the screen, each from [`screen_key`]. The shell calls it once at
    /// the start of the app ([`init`]), also for a screen that never opens. The default binds
    /// nothing.
    fn bind_keys(cx: &mut App) {
        let _ = cx;
    }
}

/// The key context of the root of the screen `name`: `Screen <name>`.
pub fn screen_context(name: &str) -> KeyContext {
    let mut context = KeyContext::default();
    context.add("Screen");
    context.add(name.to_owned());
    context
}

/// The keys that a focused kit control takes for itself (`Editor.svelte` line 1329: a button,
/// a switch, a segmented control, a slider, a select, the list tabs). A control that takes the
/// arrows sets the key context [`kit::CONTROL`] while it has the focus, and a binding of a
/// screen for one of these keys does not match then ([`screen_keys`]).
pub const CONTROL_KEYS: [&str; 10] = [
    "space", "enter", "left", "right", "up", "down", "home", "end", "pageup", "pagedown",
];

/// The keys of [`CONTROL_KEYS`] that a focused control that only presses ([`kit::PRESS`]: a
/// button, an icon button, a help glyph, a switch) holds back too (`Editor.svelte` lines 1350
/// to 1355: Space, Enter, Up and Down do nothing on a control; Left, Right, Page Up and Page
/// Down act).
pub const PRESS_KEYS: [&str; 4] = ["space", "enter", "up", "down"];

/// The context of a binding of the key `keystroke` of the screen `name`. No form matches while
/// the Keys list or the queue is open ([`kit::POPUP`]):
///
/// - a key with Ctrl or Alt (`ctrl-c`): `name && !KeyCapture && !Popup`, so it works also from
///   a text input (a text input binds its own Ctrl keys deeper, and they win there);
/// - Space, Enter, Up and Down ([`PRESS_KEYS`], also with Shift): `name && !TextInput &&
///   !KeyCapture && !Popup && !Control && !Press`, so each focused control keeps them;
/// - Left, Right, Home, End, Page Up and Page Down (the rest of [`CONTROL_KEYS`]): `name &&
///   !TextInput && !KeyCapture && !Popup && !Control`, so a control that takes the arrows keeps
///   them, and a button does not (Left seeks while `Play` has the focus);
/// - Shift+Enter and each other plain key (`f`, `delete`, `j`): `name && !TextInput &&
///   !KeyCapture && !Popup`, so it works also while a button has the focus, as in the Svelte
///   app (`Editor.svelte` line 1357: Shift+Enter splits the selected line with no `!control`).
pub fn screen_keys(name: &str, keystroke: &str) -> String {
    let last = keystroke.split(' ').next_back().unwrap_or(keystroke);
    let parts: Vec<&str> = last.split('-').collect();
    let key = parts.last().copied().unwrap_or(last);
    let modifiers = &parts[..parts.len().saturating_sub(1)];
    let command = modifiers
        .iter()
        .any(|modifier| matches!(*modifier, "ctrl" | "alt" | "cmd" | "super" | "platform"));
    let shift_enter = key == "enter" && modifiers.contains(&"shift");
    let (capture, popup) = (kit::KEY_CAPTURE, kit::POPUP);
    if command {
        format!("{name} && !{capture} && !{popup}")
    } else if PRESS_KEYS.contains(&key) && !shift_enter {
        format!(
            "{name} && !TextInput && !{capture} && !{popup} && !{} && !{}",
            kit::CONTROL,
            kit::PRESS
        )
    } else if CONTROL_KEYS.contains(&key) && !shift_enter {
        format!(
            "{name} && !TextInput && !{capture} && !{popup} && !{}",
            kit::CONTROL
        )
    } else {
        format!("{name} && !TextInput && !{capture} && !{popup}")
    }
}

/// The binding of the key `keystroke` of the screen `name` to `action`, in the context of
/// [`screen_keys`]. Bind the keys of a screen once (`cx.bind_keys`) and handle the action with
/// `.on_action(cx.listener(...))` on the root of [`screen_root`]. Example:
/// `cx.bind_keys([screen_key("space", TogglePlay, "Editor"), screen_key("f", Favorite, "Library")])`.
pub fn screen_key<A: gpui::Action>(keystroke: &'static str, action: A, name: &str) -> KeyBinding {
    KeyBinding::new(keystroke, action, Some(&screen_keys(name, keystroke)))
}

/// The root element of the screen `name` with its focus handle and key context. Add the
/// actions of the screen with `.on_action(cx.listener(...))` on it.
pub fn screen_root(name: &'static str, focus: &FocusHandle) -> Stateful<Div> {
    div()
        .id(name)
        .key_context(screen_context(name))
        .track_focus(focus)
        .size_full()
}

/// Builds the view of a screen.
type BuildScreen =
    fn(&Entity<AppModel>, &Entity<AppView>, FocusHandle, &mut Window, &mut App) -> AnyView;
/// Opens the view of a screen with a route.
type OpenScreen = fn(&AnyView, &Route, &mut Window, &mut App);
/// Tells the view of a screen that the user left it.
type LeaveScreen = fn(&AnyView, &mut Window, &mut App);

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
    /// The shell draws the screen with no cache of its own: see [`Self::own_cache`].
    pub own_cache: bool,
    build: BuildScreen,
    open: OpenScreen,
    leave: LeaveScreen,
    bind: fn(&mut App),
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
            own_cache: false,
            build: build_screen::<V>,
            open: open_screen::<V>,
            leave: leave_screen::<V>,
            bind: V::bind_keys,
        }
    }

    /// Only `--demo` has the screen.
    pub const fn demo_only(mut self) -> Self {
        self.demo_only = true;
        self
    }

    /// The screen caches its own parts, and the shell draws it with no cache around it. For a
    /// screen with a part that draws often (the picture of the player): in GPUI 0.3.0 a cached
    /// view that draws again makes each cached view inside it draw again, so a cache around
    /// the whole screen makes each part draw for each picture. With no cache around it, only
    /// the render of the screen view runs, and its cached parts stay.
    pub const fn own_cache(mut self) -> Self {
        self.own_cache = true;
        self
    }
}

fn build_screen<V: Screen>(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let (model, app) = (model.clone(), app.clone());
    cx.new(|cx| V::new(model, app, focus, window, cx)).into()
}

fn open_screen<V: Screen>(view: &AnyView, route: &Route, window: &mut Window, cx: &mut App) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.open(route, window, cx));
    }
}

fn leave_screen<V: Screen>(view: &AnyView, window: &mut Window, cx: &mut App) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.left(window, cx));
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

/// The global keys of the shell (Ctrl+1, Ctrl+,, `?`, `Q` and Esc), and the keys of each screen
/// of [`SCREENS`] ([`Screen::bind_keys`]).
pub fn init(cx: &mut App) {
    let free = Some("Fn8 && !KeyCapture");
    let plain = Some("Fn8 && !TextInput && !KeyCapture");
    cx.bind_keys([
        KeyBinding::new("ctrl-1", GoLibrary, free),
        KeyBinding::new("ctrl-,", GoSettings, free),
        KeyBinding::new("shift-/", ToggleKeys, plain),
        // Windows gives Shift+/ as the key `?` with no Shift.
        KeyBinding::new("?", ToggleKeys, plain),
        KeyBinding::new("q", ToggleQueue, plain),
        KeyBinding::new("shift-q", ToggleQueue, plain),
        KeyBinding::new("escape", CloseKeys, free),
    ]);
    for entry in SCREENS {
        (entry.bind)(cx);
    }
}

/// The handle of the Windows window of `window`, as a number (0 on the test platform). For
/// the owner of a picker and the source of a drag; on the thread of the window.
pub fn window_handle(window: &Window) -> isize {
    frame::handle(window)
}

/// A bar of the window: where a left press began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    Top,
    Status,
}

/// The root view of the window.
pub struct AppView {
    model: Entity<AppModel>,
    route: Route,
    demo: bool,
    views: HashMap<ScreenId, AnyView>,
    focus: HashMap<ScreenId, FocusHandle>,
    last_settings: Option<SharedString>,
    top_bar: Entity<TopBar>,
    status_bar: Entity<StatusBar>,
    snackbar: Entity<SnackbarView>,
    /// The queue popup: built at its first open, then kept ([`queue::QueuePopup`]).
    queue: Option<Entity<queue::QueuePopup>>,
    /// The queue was open in the last state of the popups that the shell followed.
    queue_open: bool,
    /// The Queue button of the status bar had the focus when the queue opened.
    queue_by_button: bool,
    /// The focus handle of the Queue button of the status bar.
    queue_button: FocusHandle,
    /// The count of the opens and the closes of the queue: the key of its shutter.
    queue_changes: u64,
    /// The close motion of the queue runs: the popup stays drawn until the task ends.
    queue_leaving: Option<Task<()>>,
    /// The bar where the current left press began.
    bar_press: Option<Bar>,
    frames: u64,
    /// The theme of the frame of the window (square corners, caption color, icons) that the
    /// shell applied last, and the count of the times that it applied a frame.
    frame_dark: Option<bool>,
    frame_applies: u32,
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
        let queue_button = cx.focus_handle();
        let top_bar = cx.new(|cx| TopBar::new(model.clone(), this.clone(), demo, cx));
        let status_bar = cx.new(|cx| StatusBar::new(model.clone(), queue_button.clone(), cx));
        let snackbar = cx.new(|cx| SnackbarView::new(model.clone(), window, cx));
        let subscriptions = vec![
            AppModel::observe_in(
                &model,
                PartKind::Popups,
                window,
                cx,
                |this: &mut Self, window, cx| this.follow_popups(window, cx),
            ),
            AppModel::observe(&model, PartKind::Screens, cx, |this: &mut Self, cx| {
                this.follow_screen_data(cx);
            }),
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
            // The focused control went away or turned off (a button that a click turned off,
            // a part that is no longer drawn): the open screen has the focus again, so its keys
            // and the keys of the shell go on.
            cx.on_focus_lost(window, |this, window, cx| this.focus_screen(window, cx)),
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
        if demo {
            // The demo shows a PC check with findings; a quiet model has no run of its own.
            model.update(cx, |model, cx| model.show_demo_samples(cx));
        }
        let mut view = Self {
            model,
            route: route.clone(),
            demo,
            views: HashMap::new(),
            focus: HashMap::new(),
            last_settings: None,
            top_bar,
            status_bar,
            snackbar,
            queue: None,
            queue_open: false,
            queue_by_button: false,
            queue_button,
            queue_changes: 0,
            queue_leaving: None,
            bar_press: None,
            frames: 0,
            frame_dark: None,
            frame_applies: 0,
            _subscriptions: subscriptions,
        };
        view.follow_theme(window, cx);
        view.open_route(route, true, window, cx);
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

    /// The focus handle that the shell gave to `screen`, once it built the screen.
    pub fn screen_focus(&self, screen: ScreenId) -> Option<&FocusHandle> {
        self.focus.get(&screen)
    }

    /// The count of the draws of the top bar and of the status bar (the tests of their
    /// redraws).
    pub fn bar_draws(&self, cx: &App) -> (u32, u32) {
        (
            self.top_bar.read(cx).draws(),
            self.status_bar.read(cx).draws(),
        )
    }

    /// The queue popup, once the queue opened (the shell keeps it).
    pub fn queue_popup(&self) -> Option<&Entity<queue::QueuePopup>> {
        self.queue.as_ref()
    }

    /// The app of `--demo`.
    pub fn demo(&self) -> bool {
        self.demo
    }

    /// The count of the frames that GPUI drew for the window: the root view draws in each
    /// frame that GPUI builds (a present of the last frame with no new build is not counted).
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The theme of the frame of the window that the shell applied last (`Some(true)`: dark),
    /// and the count of the times that it applied a frame.
    pub fn frame_style(&self) -> (Option<bool>, u32) {
        (self.frame_dark, self.frame_applies)
    }

    /// Open `route`. An unknown or a demo screen outside `--demo` keeps the open one. The open
    /// runs at the end of the current effect cycle, so a screen calls it from its own handler
    /// (a key or a click of the screen runs inside an update of its view, and the leave and the
    /// open update that view): the route changes after the handler returned.
    pub fn navigate(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        cx.defer_in(window, move |this, window, cx| {
            this.open_route(route, false, window, cx);
        });
    }

    fn open_route(
        &mut self,
        route: Route,
        first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        // A route from the queue (a done job opens the editor): the focus goes to the screen,
        // not back to the Queue button.
        self.queue_by_button = false;
        self.model.update(cx, |model, cx| model.close_popups(cx));
        let changed = first || self.route.screen() != entry.id;
        if changed
            && !first
            && let Some(old) = self.views.get(&self.route.screen()).cloned()
        {
            (crate::shell::entry(self.route.screen()).leave)(&old, window, cx);
        }
        let this = cx.entity();
        let view = match self.views.get(&entry.id) {
            Some(view) => view.clone(),
            None => {
                let focus = cx.focus_handle();
                self.focus.insert(entry.id, focus.clone());
                let view = (entry.build)(&self.model, &this, focus, window, cx);
                self.views.insert(entry.id, view.clone());
                view
            }
        };
        (entry.open)(&view, &route, window, cx);
        self.route = route;
        if changed && let Some(focus) = self.focus.get(&entry.id) {
            // The keys reach the new screen and the shell: the focus of the old screen is in
            // no element any more.
            window.focus(focus, cx);
        }
        let (mode, data, folder) = self.screen_item(entry.id, cx);
        self.top_bar
            .update(cx, |bar, cx| bar.set_active(entry.id, cx));
        self.status_bar.update(cx, |bar, cx| {
            bar.set_screen(!entry.keys.is_empty(), cx);
            bar.set_item(mode, data, folder, cx);
        });
        cx.notify();
    }

    /// Keep the section of Settings that is open, for the next Ctrl+, (spec section 21.8).
    pub fn keep_settings_section(&mut self, section: SharedString) {
        self.last_settings = Some(section);
    }

    /// Replace the route of the open screen with no open and no leave (`history.replaceState`
    /// of `keepNow`): the editor follows its clip after `Keep` moved it. A route of another
    /// screen changes nothing.
    pub fn replace_route(&mut self, route: Route) {
        if route.screen() == self.route.screen() {
            self.route = route;
        }
    }

    /// Give the focus to the open screen (the focus of its root): after a click in the top
    /// bar or the status bar, and when the focused control went away.
    fn focus_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.focus.get(&self.route.screen()) {
            window.focus(focus, cx);
        }
    }

    /// A left release over `bar`: the open screen gets the focus back when the press began in
    /// that bar and the queue is closed. A drag from a field or a slider that ends over a bar
    /// keeps the focus where it is, and so does the click on the Queue button that opened the
    /// queue (the popup has the focus).
    fn bar_released(&mut self, bar: Bar, window: &mut Window, cx: &mut Context<Self>) {
        let pressed = self.bar_press.take() == Some(bar);
        if pressed && !self.model.read(cx).popups(cx).queue {
            self.focus_screen(window, cx);
        }
    }

    /// The Keys list or the queue opened or closed: the queue popup hears it
    /// ([`queue::QueuePopup::shown`]), and its focus and its close motion follow.
    fn follow_popups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.model.read(cx).popups(cx).queue;
        if open != self.queue_open {
            self.queue_open = open;
            self.queue_changes += 1;
            if open {
                self.queue_opened(window, cx);
            } else {
                self.queue_closed(window, cx);
            }
        }
        cx.notify();
    }

    /// The queue opened: the popup (built at the first open) takes the focus.
    fn queue_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_by_button = self.queue_button.is_focused(window);
        self.queue_leaving = None;
        let popup = match self.queue.clone() {
            Some(popup) => popup,
            None => {
                let (model, app) = (self.model.clone(), cx.entity());
                let popup = cx.new(|cx| queue::QueuePopup::new(model, app, window, cx));
                self.queue = Some(popup.clone());
                popup
            }
        };
        popup.update(cx, |popup, cx| popup.shown(true, window, cx));
    }

    /// The queue closed. With the focus in the popup, the focus goes back to the Queue button
    /// when the button opened the queue and a key closed it (the rule of this app; Svelte
    /// keeps the focus on the button), else to the screen. With the focus outside the open
    /// screen (the root of the window after a press on the status bar, a control of a bar),
    /// the screen gets it too, so its keys act; the Queue button keeps a focus that it has.
    /// With motion, the popup stays for its close motion, then goes.
    fn queue_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(popup) = self.queue.clone() else {
            return;
        };
        let inside = popup.focus_handle(cx).contains_focused(window, cx);
        popup.update(cx, |popup, cx| popup.shown(false, window, cx));
        let in_screen = self
            .focus
            .get(&self.route.screen())
            .is_some_and(|focus| focus.contains_focused(window, cx));
        if inside && self.queue_by_button && window.last_input_was_keyboard() {
            window.focus(&self.queue_button, cx);
        } else if !in_screen && !self.queue_button.is_focused(window) {
            self.focus_screen(window, cx);
        }
        if kit::motion_on(cx) {
            let exit = kit::motion_duration(MotionToken::Exit);
            self.queue_leaving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(exit).await;
                this.update(cx, |view, cx| {
                    view.queue_leaving = None;
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    /// The queue popup above the status bar, while it is open or its close motion runs, with
    /// the shutter of `Queue.svelte` line 194 (it shows from its bottom edge up, and goes back
    /// down at the close). The popup is a cached view of its own height
    /// ([`queue::QueuePopup::height`]): a picture of the player draws it not again, and the
    /// shutter knows the full height also at the first open and after the list grew while the
    /// queue was closed.
    fn queue_box(&self, open: bool, window: &Window, cx: &App) -> Option<AnyElement> {
        let queue = self.queue.clone()?;
        let full = queue
            .read(cx)
            .height(f32::from(window.viewport_size().height));
        let body = AnyView::from(queue).cached(
            StyleRefinement::default()
                .flex_none()
                .w(px(queue::QUEUE_WIDTH))
                .h(px(full)),
        );
        let place = div()
            .absolute()
            .right(px(theme::size::SPACE_2))
            .bottom(px(theme::size::STATUSBAR_HEIGHT + theme::size::SPACE_2));
        if !kit::motion_on(cx) {
            return Some(place.child(body).into_any_element());
        }
        let (name, token) = if open {
            ("queue-shutter-in", MotionToken::Enter)
        } else {
            ("queue-shutter-out", MotionToken::Exit)
        };
        let shutter = div()
            .debug_selector(|| "queue-shutter".into())
            .flex()
            .flex_col()
            .justify_end()
            .overflow_hidden()
            .child(body)
            .with_animation(
                ElementId::NamedInteger(name.into(), self.queue_changes),
                kit::motion_animation(token, !open),
                move |el, t| {
                    let shown = if open { t } else { 1.0 - t };
                    let el = el.opacity(shown);
                    // An open queue at rest has the height of its content: a job that
                    // arrives makes it higher in the same frame.
                    if !open || t < 1.0 {
                        el.h(px(full * shown))
                    } else {
                        el
                    }
                },
            );
        Some(place.child(shutter).into_any_element())
    }

    /// The word, the data item and the folder of the data item of `screen` in the status bar
    /// ([`AppModel::set_screen_mode`], [`AppModel::set_screen_data`],
    /// [`AppModel::set_screen_folder`]).
    fn screen_item(
        &self,
        screen: ScreenId,
        cx: &App,
    ) -> (SharedString, Option<SharedString>, Option<PathBuf>) {
        let data = self.model.read(cx).screen_data(cx);
        let mode = data
            .modes
            .get(&screen)
            .cloned()
            .unwrap_or_else(|| entry(screen).mode.into());
        (
            mode,
            data.data.get(&screen).cloned(),
            data.folders.get(&screen).cloned(),
        )
    }

    /// The data, the word or the keys of a screen changed: the status bar and the Keys list
    /// follow.
    fn follow_screen_data(&mut self, cx: &mut Context<Self>) {
        let (mode, data, folder) = self.screen_item(self.route.screen(), cx);
        self.status_bar
            .update(cx, |bar, cx| bar.set_item(mode, data, folder, cx));
        if self.model.read(cx).popups(cx).keys {
            cx.notify();
        }
    }

    /// The first page: `Updated` after an update (not on the first run: [`start_route`] opened
    /// Setup), and the first folder scan.
    fn first_page(&mut self, window: &Window, cx: &mut Context<Self>) {
        let task = self.model.read(cx).call(cx, |app| {
            app.scan_library_once();
            app.take_updated()
        });
        cx.spawn_in(window, async move |this, cx| {
            let updated = task.await;
            this.update_in(cx, |view, window, cx| {
                if let Some(version) = updated
                    && view.route.screen() != ScreenId::Setup
                {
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

    /// The theme of the config (`ui.theme`), with the appearance of Windows for `System`. The
    /// frame of the window follows it, also for the first theme (the global theme can be dark
    /// already: the frame is applied once for each theme of the window).
    fn follow_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setting = self
            .model
            .read(cx)
            .config(cx)
            .map(|config| config.ui.theme)
            .unwrap_or_default();
        let dark = Theme::is_dark(setting, window.appearance());
        let changed = Theme::set(dark, cx);
        if self.frame_dark != Some(dark) {
            frame::apply(window, dark);
            self.frame_dark = Some(dark);
            self.frame_applies += 1;
        }
        if changed {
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

    /// The Keys list of the open screen.
    fn keys_list(&self, cx: &App) -> KeysList {
        let screen = self.route.screen();
        let items = match self.model.read(cx).screen_data(cx).keys.get(&screen) {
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
        let own_cache = entry(self.route.screen()).own_cache;
        let library = cx.entity();
        let settings = cx.entity();
        let keys_model = self.model.clone();
        let queue_model = self.model.clone();
        let close_model = self.model.clone();
        let press = cx.entity();
        let (top_down, top_up) = (cx.entity(), cx.entity());
        let (status_down, status_up) = (cx.entity(), cx.entity());
        let popup = popups.keys || popups.queue;
        let queue = (popups.queue || self.queue_leaving.is_some())
            .then(|| self.queue_box(popups.queue, window, cx))
            .flatten();
        kit::root("app", window, cx)
            // Each left press starts outside the bars until a bar takes it.
            .capture_any_mouse_down(move |_, _, cx| {
                press.update(cx, |app, _| app.bar_press = None);
            })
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
                    let popups = model.popups(cx);
                    if popups.keys {
                        model.toggle_keys(cx);
                    } else if popups.queue {
                        model.toggle_queue(cx);
                    } else {
                        cx.propagate();
                    }
                });
            })
            // A click in the top bar or the status bar gives the focus back to the screen, so
            // its keys go on (the Svelte app takes them on the window): only a press that began
            // in that bar, and not while the queue is open.
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        top_down.update(cx, |app, _| app.bar_press = Some(Bar::Top));
                    })
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                        top_up.update(cx, |app, cx| app.bar_released(Bar::Top, window, cx));
                    })
                    .child(
                        AnyView::from(self.top_bar.clone()).cached(
                            StyleRefinement::default()
                                .flex_none()
                                .w_full()
                                .h(px(theme::size::TOPBAR_HEIGHT)),
                        ),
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
                        // While the Keys list or the queue is open, no key of the screen acts.
                        div()
                            .when(popup, |el| el.key_context(kit::POPUP))
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .map(|el| {
                                if own_cache {
                                    el.child(div().size_full().child(screen))
                                } else {
                                    el.child(screen.cached(StyleRefinement::default().size_full()))
                                }
                            })
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w_full()
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                status_down.update(cx, |app, _| app.bar_press = Some(Bar::Status));
                            })
                            .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                                status_up.update(cx, |app, cx| {
                                    app.bar_released(Bar::Status, window, cx);
                                });
                            })
                            .child(
                                AnyView::from(self.status_bar.clone()).cached(
                                    StyleRefinement::default()
                                        .flex_none()
                                        .w_full()
                                        .h(px(theme::size::STATUSBAR_HEIGHT)),
                                ),
                            ),
                    )
                    .when(popups.keys, |el| {
                        el.child(
                            div()
                                .absolute()
                                .right(px(theme::size::SPACE_2))
                                .bottom(px(theme::size::STATUSBAR_HEIGHT + theme::size::SPACE_2))
                                .child(self.keys_list(cx)),
                        )
                    })
                    .children(queue)
                    // A cached view: a picture of the player (a notify of a view inside the
                    // screen draws each ancestor again) does not draw the snackbar again.
                    .child(
                        AnyView::from(self.snackbar.clone()).cached(
                            StyleRefinement::default()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                        ),
                    ),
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
        // The least size of the old app (its Tauri config): the Library, the timeline, the top
        // bar and the first run have no check below it.
        window_min_size: Some(size(px(960.0), px(600.0))),
        app_id: Some("fn8".into()),
        ..Default::default()
    }
}

/// The title of the window of the real app.
pub const TITLE: &str = "fn8";
/// The title of the window of `--demo`.
pub const DEMO_TITLE: &str = "fn8 demo";
/// The file of the log of `--demo --stats`, in the temp folder of the user.
pub const DEMO_LOG: &str = "fn8-demo.log";

/// How the program starts.
#[derive(Clone, Debug, Default)]
pub struct Launch {
    /// `--demo`: the mock backend with sample clips, the tab `Kit`, no recorder start, no
    /// real call ([`crate::model::RealCall`]) and no file of the user.
    pub demo: bool,
    /// `--stats`: 1 log line each second with the frames drawn, the CPU time, the private
    /// memory and the size of the window.
    pub stats: bool,
    /// The flags of `fn8_ui`: `--updated <version>`, `--screen library|settings`.
    pub flags: fn8_ui::Flags,
}

/// Where the log of a launch goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogPlan {
    /// The real app: `fn8-ui.log` in the log folder of fn8, after the single-instance claim
    /// (`fn8_ui::claim_instance`).
    App,
    /// `--demo --stats`: this file, new at each run. No file of the app is touched.
    Demo(PathBuf),
    /// `--demo`: no file; stderr only.
    None,
}

/// The log of `launch`, with the temp folder `temp` of the user.
pub fn log_plan(launch: &Launch, temp: &Path) -> LogPlan {
    match (launch.demo, launch.stats) {
        (false, _) => LogPlan::App,
        (true, true) => LogPlan::Demo(temp.join(DEMO_LOG)),
        (true, false) => LogPlan::None,
    }
}

/// Open the log file of the demo at `path`: a new empty file at each run.
pub fn open_demo_log(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::create(path)
}

/// What [`start_log`] did.
pub enum LogStart {
    /// The real app claimed the single instance and logs to `fn8-ui.log`: keep the guard until
    /// the app ends.
    App(fn8_ui::SingleInstanceGuard),
    /// Another fn8 window runs and came to the front: this start ends.
    Second,
    /// The demo: its log is this file (`--demo --stats`), or stderr (`None`). No file of the
    /// app is touched.
    Demo(Option<PathBuf>),
}

/// Start the log of `launch` by its plan ([`log_plan`]), with the temp folder `temp` of the
/// user. `main` calls it before [`run`], and `tests/model.rs` calls it for the demo.
pub fn start_log(launch: &Launch, temp: &Path) -> LogStart {
    match log_plan(launch, temp) {
        LogPlan::App => match fn8_ui::claim_instance() {
            Some(guard) => LogStart::App(guard),
            None => LogStart::Second,
        },
        LogPlan::Demo(path) => match open_demo_log(&path) {
            Ok(file) => {
                // A second log in 1 process (a test) keeps the first one.
                tracing_subscriber::fmt()
                    .with_max_level(tracing::Level::INFO)
                    .with_ansi(false)
                    .with_writer(std::sync::Mutex::new(file))
                    .try_init()
                    .ok();
                LogStart::Demo(Some(path))
            }
            Err(_) => {
                fn8_ui::app_log::init_stderr();
                LogStart::Demo(None)
            }
        },
        LogPlan::None => {
            fn8_ui::app_log::init_stderr();
            LogStart::Demo(None)
        }
    }
}

/// The empty window while the backend opens: the background of the theme.
struct Opening;

impl Render for Opening {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        kit::root("opening", window, cx)
    }
}

/// The app of a launch, on the background executor: the mock app for `--demo`, else the real
/// backend (it starts the recorder when its pipe is absent); and whether the first run must
/// show (`isFirstRun` of `App.svelte`, read before the first screen opens).
fn open_app(launch: &Launch) -> Result<(Arc<AppState>, bool), String> {
    let app = if launch.demo {
        quiet_app(Arc::new(fn8_ui::MockBackend::new()))
    } else {
        let updated = launch.flags.updated.clone();
        let backend = fn8_ui::open_backend(updated.is_some()).map_err(|error| error.to_string())?;
        AppState::new(Arc::new(backend), updated)
    };
    let first = app.is_first_run().unwrap_or(false);
    Ok((app, first))
}

/// The end of the app: write the newest config and the edits of the editor that no write
/// stored (a close with a write in flight or waiting, or within the 400 ms of the store of the
/// edits), then shut the app down.
pub fn end_app(app: &AppState, flush: Option<&ConfigFlush>, edits: Option<&EditsFlush>) {
    if let Some(flush) = flush
        && flush.flush(app)
    {
        tracing::info!("wrote the newest config at the end");
    }
    if let Some(edits) = edits {
        let written = edits.flush(app);
        if written > 0 {
            tracing::info!("stored the edits of {written} clips at the end");
        }
    }
    app.shutdown();
}

/// What [`end_app`] needs: the app and the flushes of its model.
#[derive(Default)]
struct Opened {
    app: Option<Arc<AppState>>,
    flush: Option<Arc<ConfigFlush>>,
    edits: Option<Arc<EditsFlush>>,
}

/// The end of the app ([`end_app`]), exactly once.
///
/// GPUI runs its quit callbacks (`App::on_app_quit`) at each quit of the app, and also at a
/// sign-out or a shutdown of Windows (`WM_ENDSESSION`), where it then ends the process at once
/// with `std::process::exit(0)`: a step after `run` never runs there. So the end is a quit
/// callback ([`AppEnd::end_at_quit`]). GPUI waits at most `gpui::SHUTDOWN_TIMEOUT` (200 ms)
/// for the future that a callback gives; the steps run before the callback gives its future (an
/// empty one), so that limit never cuts them. GPUI runs no quit callback when the state of the
/// app is in use at the quit (the `on_quit` of the platform in `Application::new`): the call
/// after `run` returns covers that path, and a second call does nothing.
#[derive(Default)]
pub struct AppEnd {
    opened: std::cell::RefCell<Opened>,
    done: std::cell::Cell<bool>,
}

impl AppEnd {
    /// Keep `app` and the config flush and the edits flush of its `model` for the end.
    pub fn keep(&self, app: Arc<AppState>, model: &AppModel) {
        *self.opened.borrow_mut() = Opened {
            app: Some(app),
            flush: Some(model.config_flush()),
            edits: Some(model.edits_flush()),
        };
    }

    /// Run [`AppEnd::end`] in the quit callbacks of GPUI.
    pub fn end_at_quit(self: &std::rc::Rc<Self>, cx: &App) {
        let end = std::rc::Rc::clone(self);
        cx.on_app_quit(move |_| {
            end.end();
            async {}
        })
        .detach();
    }

    /// The end steps ([`end_app`]) at the first call; each later call does nothing. True: this
    /// call ran them (with no app kept, the backend did not open and nothing must end).
    pub fn end(&self) -> bool {
        if self.done.replace(true) {
            return false;
        }
        let opened = self.opened.borrow();
        if let Some(app) = opened.app.as_ref() {
            end_app(app, opened.flush.as_deref(), opened.edits.as_deref());
        }
        true
    }
}

/// Why the window of a start did not open ([`open_app_window`]).
#[derive(Debug)]
pub enum StartError {
    /// The window did not open (GPUI found no graphics device, or Windows gave no window).
    Window(String),
    /// The backend did not open.
    Backend(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::Window(error) => write!(f, "cannot open the window: {error}"),
            StartError::Backend(error) => write!(f, "cannot open the backend: {error}"),
        }
    }
}

/// The start of the window that [`run`] and the smoke run ([`smoke`]) share. The window opens
/// with the empty root `Opening` in the frame of the dark theme (the window never shows the
/// round corners and the light title bar of Windows while the app loads); the backend and the
/// answer of its first run (`open`, as [`open_app`] gives them) and the font list load on the
/// background executor; then the root becomes the [`AppView`] of a model of the app on the
/// route of [`start_route`] (Setup on a first run), which opens the first page (`Updated`
/// after `--updated`). The automatic update check starts (a quiet model never checks). `end`
/// keeps the app and the flushes of the model for the end of the app.
pub fn open_app_window(
    launch: &Launch,
    options: WindowOptions,
    startup: Startup,
    open: impl FnOnce() -> Result<(Arc<AppState>, bool), String> + Send + 'static,
    end: &std::rc::Rc<AppEnd>,
    cx: &mut App,
) -> Task<Result<gpui::WindowHandle<AppView>, StartError>> {
    let text_system = Arc::clone(cx.text_system());
    let font = cx.background_spawn(async move { theme::pick_font(&text_system.all_font_names()) });
    let app = cx.background_spawn(async move { open() });
    let window = cx.open_window(options, |window, cx| {
        frame::apply(window, true);
        cx.new(|_| Opening)
    });
    let launch = launch.clone();
    let end = std::rc::Rc::clone(end);
    cx.spawn(async move |cx| {
        let window = window
            .await
            .map_err(|error| StartError::Window(error.to_string()))?;
        let font = font.await;
        let app = app.await;
        cx.update(|cx| Theme::set_font(font, cx));
        let (app, first) = app.map_err(StartError::Backend)?;
        let route = start_route(&launch, first);
        let handle: AnyWindowHandle = window.into();
        cx.update_window(handle, |_, window, cx| {
            let model = cx.new(|cx| AppModel::new(Arc::clone(&app), startup, cx));
            end.keep(app, model.read(cx));
            model.update(cx, |model, cx| {
                model.start_update_checks(cx);
            });
            window.replace_root(cx, |window, cx| {
                AppView::new(model, route, launch.demo, window, cx)
            });
        })
        .map_err(|error| StartError::Window(error.to_string()))?;
        Ok(gpui::WindowHandle::new(handle.window_id()))
    })
}

/// True from the start of [`run`] until its screen is in the window: a failure in that time
/// shows the box of [`no_window_text`] ([`show_start_failure`]).
static START_BOX: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The text of the box of a start whose window cannot open, with the path of the log file
/// `log` (`fn8-ui.log`) that has the reason.
pub fn no_window_text(log: Option<&Path>) -> String {
    let text = "fn8 cannot open its window. The log has the reason.";
    match log {
        Some(log) => format!("{text}\n{}", log.display()),
        None => text.to_owned(),
    }
}

/// Show the box of [`no_window_text`] (the title `fn8`), once, when the start of [`run`] did
/// not reach its screen: on the error path of the window, and from the panic hook of `main`
/// for a panic on the main thread. The release build has no console, so the box is the only
/// sign. Never in the smoke run or a test: they never start [`run`]. The box runs on a thread
/// of its own while this thread waits, so it handles no message of the window of GPUI, whose
/// state can be in use (a panic inside an update).
pub fn show_start_failure() {
    if !START_BOX.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let log = fn8_ui::app_log::folder()
        .map(|dir| dir.join(fn8_types::logs::log_name(fn8_ui::app_log::LOG_BASE, 0)));
    let text = no_window_text(log.as_deref());
    let shown = std::thread::Builder::new()
        .name("fn8-start-failure".into())
        .spawn(move || {
            use windows::Win32::UI::WindowsAndMessaging::{
                MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
            };
            use windows::core::HSTRING;
            // SAFETY: 2 strings that live for the call, and no owner window.
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(text),
                    &HSTRING::from("fn8"),
                    MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
                );
            }
        });
    if let Ok(thread) = shown {
        thread.join().ok();
    }
}

/// Run the app until its window closes ([`open_app_window`]), then end the app once
/// ([`AppEnd`]). Returns the exit code: 0, or 1 when the backend or the window did not open
/// (as the old app). A window that cannot open shows [`show_start_failure`].
pub fn run(launch: Launch) -> i32 {
    START_BOX.store(true, std::sync::atomic::Ordering::Release);
    let end = std::rc::Rc::new(AppEnd::default());
    let code = std::rc::Rc::new(std::cell::Cell::new(0));
    let (app_end, app_code) = (std::rc::Rc::clone(&end), std::rc::Rc::clone(&code));
    gpui_platform::application()
        .with_assets(crate::icons::Assets)
        .run(move |cx: &mut App| {
            kit::init(cx);
            init(cx);
            app_end.end_at_quit(cx);
            let title = if launch.demo { DEMO_TITLE } else { TITLE };
            let options = window_options(title, cx);
            let startup = if launch.demo {
                Startup::Quiet
            } else {
                Startup::Real
            };
            let open_launch = launch.clone();
            let opened = open_app_window(
                &launch,
                options,
                startup,
                move || open_app(&open_launch),
                &app_end,
                cx,
            );
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
            cx.spawn(async move |cx| {
                let window = match opened.await {
                    Ok(window) => window,
                    Err(error) => {
                        tracing::error!("{error}");
                        app_code.set(1);
                        if matches!(error, StartError::Window(_)) {
                            show_start_failure();
                        }
                        START_BOX.store(false, std::sync::atomic::Ordering::Release);
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                START_BOX.store(false, std::sync::atomic::Ordering::Release);
                let view = window.update(cx, |_, _, cx| cx.entity().downgrade());
                if let (Ok(view), true) = (view, launch.stats) {
                    stats(view, window.into(), launch.demo, cx).await;
                }
            })
            .detach();
        });
    end.end();
    code.get()
}

/// The first route of a launch: Setup on the first run (`App.svelte` line 129: the first run
/// wins over `--screen` and `Updated`), else `--screen`, else the Library. The first run
/// opens no other screen before Setup.
pub fn start_route(launch: &Launch, first_run: bool) -> Route {
    if first_run {
        return Route::Setup { step: 1 };
    }
    match launch.flags.screen {
        Some(screen) => Route::from(screen),
        None => Route::Library,
    }
}

/// The first line of `--stats`: the version and the kind of the build.
pub fn stats_header(version: &str, demo: bool) -> String {
    format!(
        "stats: fn8-ui {version} {}",
        if demo { "demo" } else { "real" }
    )
}

/// One line of `--stats`: the frames that GPUI drew in that second ([`AppView::frames`]), the
/// CPU time of the process in that second, the private memory, the size of the window in
/// logical px, and the scale factor of the window (at 150 %, a window of 2560 device px is
/// 1707 logical px).
pub fn stats_line(
    frames: u64,
    cpu: Duration,
    private_bytes: u64,
    width: f32,
    height: f32,
    scale: f32,
) -> String {
    format!(
        "stats: {frames} frames, {:.1} ms CPU, {:.1} MB private, {width:.0}x{height:.0} at {:.0} %",
        cpu.as_secs_f64() * 1000.0,
        private_bytes as f64 / 1_000_000.0,
        scale * 100.0,
    )
}

/// `--stats`: a first line with the build, then each second 1 line ([`stats_line`]). It ends
/// with the window.
async fn stats(
    view: gpui::WeakEntity<AppView>,
    window: AnyWindowHandle,
    demo: bool,
    cx: &mut gpui::AsyncApp,
) {
    tracing::info!("{}", stats_header(env!("CARGO_PKG_VERSION"), demo));
    let mut frames = 0;
    let mut cpu = frame::process_cpu_time();
    loop {
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let Some(now) = cx.update(|cx| view.upgrade().map(|view| view.read(cx).frames())) else {
            return;
        };
        let (size, scale) = cx
            .update_window(window, |_, window, _| {
                (window.viewport_size(), window.scale_factor())
            })
            .unwrap_or((Default::default(), 1.0));
        let cpu_now = frame::process_cpu_time();
        tracing::info!(
            "{}",
            stats_line(
                now - frames,
                cpu_now.saturating_sub(cpu),
                frame::private_bytes(),
                f32::from(size.width),
                f32::from(size.height),
                scale,
            )
        );
        frames = now;
        cpu = cpu_now;
    }
}
