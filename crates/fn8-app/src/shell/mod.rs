//! The window of the app: the top bar, the screen, the snackbar and the change between the
//! screens. Each screen draws its own status bar ([`StatusBar`]).
//!
//! # How a screen joins
//!
//! A screen is a GPUI view in its own file under `src/screens/`. It joins with 1 line in
//! [`SCREENS`]: a [`ScreenEntry`] with its ID, its tab in the top bar (or none), and the
//! function that builds its view from the model and an argument (the section of Settings,
//! the path of a clip). [`AppView::navigate`] changes the screen.

mod frame;
mod status_bar;
mod top_bar;

pub use frame::size_hidden_windows;
pub use status_bar::{QueueView, StatusBar};
pub use top_bar::{StatusView, TopBar, modes};

use std::sync::Arc;

use fn8_ui::Backend;
use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, px, size,
};

use crate::kit::{self, SnackbarView};
use crate::model::AppModel;
use crate::screens;
use crate::theme::Theme;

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

/// The function that builds the view of a screen: the model, the argument of the route
/// (`None`: the default of the screen).
pub type BuildScreen =
    fn(&Entity<AppModel>, Option<SharedString>, &Entity<AppView>, &mut Window, &mut App) -> AnyView;

/// One screen of the app.
#[derive(Clone, Copy)]
pub struct ScreenEntry {
    /// The ID of the route, for example `settings`.
    pub id: &'static str,
    /// The word of its tab in the top bar, or `None` (the editor, the first run).
    pub tab: Option<&'static str>,
    /// The key of the tab for its tooltip, for example `Ctrl+,`.
    pub key_hint: Option<&'static str>,
    /// Builds the view.
    pub build: BuildScreen,
}

/// The screens of the app, in the order of the tabs. A screen package adds 1 line here.
pub const SCREENS: &[ScreenEntry] = &[screens::settings::ENTRY];

/// The ID of the Library screen (Ctrl+1).
pub const LIBRARY: &str = "library";
/// The ID of the Settings screen (Ctrl+,).
pub const SETTINGS: &str = "settings";

/// The key context of the shell: the keys of the shell work outside a text input.
const CONTEXT: &str = "Fn8";

/// The global keys of the shell: Ctrl+1, Ctrl+,, `?`, `Q` and Esc.
pub fn init(cx: &mut App) {
    let plain = Some("Fn8 && !TextInput");
    cx.bind_keys([
        KeyBinding::new("ctrl-1", GoLibrary, Some(CONTEXT)),
        KeyBinding::new("ctrl-,", GoSettings, Some(CONTEXT)),
        KeyBinding::new("shift-/", ToggleKeys, plain),
        KeyBinding::new("q", ToggleQueue, plain),
        KeyBinding::new("escape", CloseKeys, Some(CONTEXT)),
    ]);
}

/// The root view of the window.
pub struct AppView {
    model: Entity<AppModel>,
    screen: &'static str,
    view: Option<AnyView>,
    last_settings: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    /// The window of `model`, on the screen `start` with `argument`.
    pub fn new(
        model: Entity<AppModel>,
        start: &'static str,
        argument: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_in(&model, window, |this, _, window, cx| {
                this.follow_theme(window, cx);
                cx.notify();
            }),
            cx.observe_window_appearance(window, |this, window, cx| this.follow_theme(window, cx)),
        ];
        let mut view = Self {
            model,
            screen: start,
            view: None,
            last_settings: None,
            _subscriptions: subscriptions,
        };
        view.follow_theme(window, cx);
        view.navigate(start, argument, window, cx);
        view
    }

    /// The model of the window.
    pub fn model(&self) -> &Entity<AppModel> {
        &self.model
    }

    /// The ID of the open screen.
    pub fn screen(&self) -> &'static str {
        self.screen
    }

    /// Open the screen `id` with `argument`. An unknown screen keeps the open one.
    pub fn navigate(
        &mut self,
        id: &'static str,
        argument: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = SCREENS.iter().find(|entry| entry.id == id) else {
            return;
        };
        let argument = if id == SETTINGS {
            argument.or_else(|| self.last_settings.clone())
        } else {
            argument
        };
        if id == SETTINGS {
            self.last_settings = argument.clone();
        }
        self.model.update(cx, |model, cx| model.close_popups(cx));
        let this = cx.entity();
        self.view = Some((entry.build)(&self.model, argument, &this, window, cx));
        self.screen = entry.id;
        cx.notify();
    }

    /// Keep the section of Settings that is open, for the next Ctrl+, (spec section 21.8).
    pub fn keep_settings_section(&mut self, section: SharedString) {
        self.last_settings = Some(section);
    }

    /// The theme of the config (`ui.theme`), with the appearance of Windows for `System`.
    fn follow_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let setting = self
            .model
            .read(cx)
            .config()
            .map(|config| config.ui.theme)
            .unwrap_or_default();
        let dark = Theme::is_dark(setting, window.appearance());
        if Theme::set(dark, cx) {
            frame::apply(window, dark);
            cx.notify();
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let model = self.model.clone();
        let keys_model = self.model.clone();
        let queue_model = self.model.clone();
        let close_model = self.model.clone();
        let library = cx.entity();
        let settings = cx.entity();
        kit::root("app", window, cx)
            .on_action(move |_: &GoLibrary, window, cx| {
                library.update(cx, |app, cx| app.navigate(LIBRARY, None, window, cx));
            })
            .on_action(move |_: &GoSettings, window, cx| {
                settings.update(cx, |app, cx| app.navigate(SETTINGS, None, window, cx));
            })
            .on_action(move |_: &ToggleKeys, _, cx| {
                keys_model.update(cx, |model, cx| model.toggle_keys(cx));
            })
            .on_action(move |_: &ToggleQueue, _, cx| {
                queue_model.update(cx, |model, cx| model.toggle_queue(cx));
            })
            .on_action(move |_: &CloseKeys, _, cx| {
                close_model.update(cx, |model, cx| {
                    if model.keys_open() {
                        model.toggle_keys(cx);
                    } else {
                        cx.propagate();
                    }
                });
            })
            .child(TopBar::new(this, model.clone(), self.screen.into()))
            .child(
                div()
                    .id("screen")
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .children(self.view.clone())
                    .child(SnackbarView::new(model)),
            )
    }
}

/// The options of the window: 1280 x 800 in the middle of the main screen, the title `fn8`,
/// the title bar of Windows (its color follows the theme).
pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("fn8".into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(800.0), px(500.0))),
        app_id: Some("fn8".into()),
        ..Default::default()
    }
}

/// Run the app with `backend` until its window closes: the key bindings, the model, the
/// window on the screen `start`.
pub fn run(backend: Arc<dyn Backend>, start: &'static str, argument: Option<SharedString>) {
    gpui_platform::application()
        .with_assets(crate::icons::Assets)
        .run(move |cx: &mut App| {
            kit::init(cx);
            init(cx);
            let model = cx.new(|cx| AppModel::new(backend, cx));
            let options = window_options(cx);
            let opened = cx.open_window(options, move |window, cx| {
                let view = cx.new(|cx| AppView::new(model, start, argument, window, cx));
                frame::apply(window, crate::theme::theme(cx).dark);
                view
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    tracing::error!("cannot open the window: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
