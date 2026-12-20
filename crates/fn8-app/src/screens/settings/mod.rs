//! Settings (`design/v2/spec.md` section 7, `Settings.svelte`): one section at a time, one
//! row for each setting, a help glyph for each explanation. A change applies at once: the
//! config file is written on each change.
//!
//! # How a section joins
//!
//! A section is a view in its own file under `src/screens/settings/` that implements
//! [`Section`]: it keeps its own state (text inputs, lists that it reads from the app,
//! subscriptions) and draws its rows with [`row`]. Settings builds it the first time the user
//! opens it and keeps it. Each section has its line in [`SECTIONS`] and its file already;
//! a package fills only its own file. A section that draws nothing shows its title only.
//!
//! A route that names a section with `test` or `change` gives the section the order once
//! ([`Section::order`]; the save key is in the section `Save`). [`Section::shown`] tells a
//! section that it shows or hides, so a mic meter runs only while its section shows.

mod app;
mod audio;
mod capture;
mod clip;
mod games;
mod highlights;
mod pc_check;
mod save;
mod storage;
mod subtitles;

use std::collections::HashMap;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

pub use capture::CaptureSection;
pub use save::SaveSection;

use crate::kit::{self, Help, InfoBar, MarkKind, ScrollArea, StyleExt as _, text};
use crate::model::{AppModel, PartKind};
use crate::shell::{AppView, Route, Screen, ScreenEntry, ScreenId, screen_root};
use crate::theme::{font, size, theme};

/// The keys of the Keys list of Settings.
const KEYS: &[(&str, &str)] = &[
    ("Tab", "Next"),
    ("Up/Down", "Section"),
    ("Q", "Queue"),
    ("Ctrl+1", "Library"),
];

/// The entry of Settings in [`crate::shell::SCREENS`].
pub const ENTRY: ScreenEntry = ScreenEntry::of::<SettingsView>(
    ScreenId::Settings,
    Some("Settings"),
    Some("Ctrl+,"),
    "Settings",
    KEYS,
);

/// An order of a route for a section: the tray of the recorder and a PC check finding ask the
/// section `Save` to start the test or the change of the save key (`Settings.svelte`:
/// `startTest`, `startChange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionOrder {
    /// Start the test of the save key.
    Test,
    /// Start the change of the save key.
    Change,
}

/// A section of Settings: a view with its own state, built once and kept.
pub trait Section: Render + Sized {
    /// The view of the section. It runs inside an update of the app view: do not read or
    /// update `app` here.
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self;

    /// An order of the route that names this section, once for each route (also when the
    /// section exists already). The default does nothing.
    fn order(&mut self, order: SectionOrder, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (order, window, cx);
    }

    /// The section shows (`true`: the user opened it, or Settings opened on it) or hides
    /// (another section, or the user left Settings): a mic meter starts or stops. The default
    /// does nothing.
    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (shown, window, cx);
    }
}

/// Builds the view of a section.
type BuildSection = fn(&Entity<AppModel>, &Entity<AppView>, &mut Window, &mut App) -> AnyView;
/// Gives an order to the view of a section.
type OrderSection = fn(&AnyView, SectionOrder, &mut Window, &mut App);
/// Tells the view of a section that it shows or hides.
type ShowSection = fn(&AnyView, bool, &mut Window, &mut App);

/// One section of Settings.
#[derive(Clone, Copy)]
pub struct SectionEntry {
    /// The name in the list, for example `PC check`.
    pub name: &'static str,
    build: BuildSection,
    order: OrderSection,
    shown: ShowSection,
}

impl SectionEntry {
    /// The entry of the section view `V` with the name `name`.
    pub const fn of<V: Section>(name: &'static str) -> Self {
        Self {
            name,
            build: build_section::<V>,
            order: order_section::<V>,
            shown: show_section::<V>,
        }
    }
}

fn build_section<V: Section>(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let (model, app) = (model.clone(), app.clone());
    cx.new(|cx| V::new(model, app, window, cx)).into()
}

fn order_section<V: Section>(
    view: &AnyView,
    order: SectionOrder,
    window: &mut Window,
    cx: &mut App,
) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.order(order, window, cx));
    }
}

fn show_section<V: Section>(view: &AnyView, shown: bool, window: &mut Window, cx: &mut App) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.shown(shown, window, cx));
    }
}

/// The sections of Settings, in the order of the list (spec sections 20.4 and 21.4). Each line
/// is 1 section.
pub const SECTIONS: &[SectionEntry] = &[
    SectionEntry::of::<clip::ClipSection>("Clip"),
    SectionEntry::of::<capture::CaptureSection>("Capture"),
    SectionEntry::of::<audio::AudioSection>("Audio"),
    SectionEntry::of::<save::SaveSection>("Save"),
    SectionEntry::of::<storage::StorageSection>("Storage"),
    SectionEntry::of::<games::GamesSection>("Games"),
    SectionEntry::of::<highlights::HighlightsSection>("Highlights"),
    SectionEntry::of::<subtitles::SubtitlesSection>("Subtitles"),
    SectionEntry::of::<pc_check::PcCheckSection>("PC check"),
    SectionEntry::of::<app::AppSection>("App"),
];

/// The address part of a section: `pc-check` for `PC check`.
pub fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// The index of the section of `slug`, else `Clip`.
pub fn section_index(slug_name: Option<&str>) -> usize {
    slug_name
        .and_then(|wanted| SECTIONS.iter().position(|entry| slug(entry.name) == wanted))
        .unwrap_or(0)
}

/// The Settings screen.
pub struct SettingsView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    focus: FocusHandle,
    section: usize,
    sections: HashMap<usize, AnyView>,
    /// The section that was told that it shows ([`Section::shown`]).
    showing: Option<usize>,
    nav: Vec<FocusHandle>,
    /// The scroll position of the pane: it outlives a change of the screen.
    pane: ScrollHandle,
    config_path: Option<SharedString>,
    _observe: Subscription,
}

impl Screen for SettingsView {
    fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        focus: FocusHandle,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify());
        let path = model.read(cx).call(cx, |app| app.backend().config_path());
        cx.spawn(async move |this, cx| {
            if let Some(path) = path.await {
                this.update(cx, |view, cx| {
                    view.config_path = Some(path.display().to_string().into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        // The version is the data item of the status bar.
        model.update(cx, |model, cx| {
            model.set_screen_data(
                ScreenId::Settings,
                Some(format!("fn8 {}", env!("CARGO_PKG_VERSION")).into()),
                cx,
            );
        });
        Self {
            model,
            app,
            focus,
            section: 0,
            sections: HashMap::new(),
            showing: None,
            nav: SECTIONS
                .iter()
                .enumerate()
                .map(|(index, _)| cx.focus_handle().tab_stop(index == 0))
                .collect(),
            pane: ScrollHandle::new(),
            config_path: None,
            _observe: observe,
        }
    }

    fn open(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let Route::Settings {
            section,
            test,
            change,
        } = route
        else {
            return;
        };
        let index = section_index(section.as_deref());
        self.select(index, window, cx);
        self.show(Some(index), window, cx);
        let orders = [(*test, SectionOrder::Test), (*change, SectionOrder::Change)];
        let view = self.section_view(window, cx);
        for (asked, order) in orders {
            if asked {
                (SECTIONS[index].order)(&view, order, window, cx);
            }
        }
    }

    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(None, window, cx);
    }
}

impl SettingsView {
    /// The open section.
    pub fn section(&self) -> &'static str {
        SECTIONS[self.section].name
    }

    /// The view of the section `name`, once Settings built it.
    pub fn section_of(&self, name: &str) -> Option<&AnyView> {
        let index = SECTIONS.iter().position(|entry| entry.name == name)?;
        self.sections.get(&index)
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = index % SECTIONS.len();
        self.nav[self.section] = self.nav[self.section].clone().tab_stop(false);
        self.section = index;
        self.nav[index] = self.nav[index].clone().tab_stop(true);
        self.section_view(window, cx);
        cx.notify();
    }

    /// Tell the sections that `index` shows (`None`: no section shows).
    fn show(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing == index {
            return;
        }
        if let Some(old) = self.showing
            && let Some(view) = self.sections.get(&old).cloned()
        {
            (SECTIONS[old].shown)(&view, false, window, cx);
        }
        self.showing = index;
        if let Some(new) = index
            && let Some(view) = self.sections.get(&new).cloned()
        {
            (SECTIONS[new].shown)(&view, true, window, cx);
        }
    }

    /// Open the section at `index` (a click or an arrow key in the list).
    pub fn open_section(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(index, window, cx);
        self.show(Some(self.section), window, cx);
        let slug = SharedString::from(slug(SECTIONS[self.section].name));
        self.app
            .update(cx, |app, _| app.keep_settings_section(slug));
    }

    /// The view of the open section: built the first time, then kept.
    fn section_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyView {
        if let Some(view) = self.sections.get(&self.section) {
            return view.clone();
        }
        let view = (SECTIONS[self.section].build)(&self.model, &self.app, window, cx);
        self.sections.insert(self.section, view.clone());
        view
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let items = SECTIONS.iter().enumerate().map(|(index, entry)| {
            let name = entry.name;
            let current = index == self.section;
            let this = cx.entity();
            let keys = cx.entity();
            let focus = self.nav[index].clone();
            let id = SharedString::from(format!("section-{}", slug(name)));
            div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(Role::Link)
                .aria_label(name)
                .aria_selected(current)
                .track_focus(&focus)
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .h(px(size::CONTROL_HEIGHT))
                .pl(px(size::SPACE_4 - size::LINE_STRONG))
                .pr(px(size::SPACE_4))
                .border_l(px(size::LINE_STRONG))
                .whitespace_nowrap()
                .cursor_pointer()
                .map(|el| {
                    if current {
                        el.border_color(c.text)
                            .bg(c.selected)
                            .text_color(c.text)
                            .font_weight(FontWeight::BOLD)
                    } else {
                        el.border_color(kit::transparent())
                            .text_color(c.text_secondary)
                            .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                    }
                })
                .on_click(move |_, window, cx| {
                    this.update(cx, |view, cx| view.open_section(index, window, cx));
                })
                .on_key_down(move |event, window, cx| {
                    let step = match kit::key(event) {
                        Some("down") => 1,
                        Some("up") => SECTIONS.len() - 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    keys.update(cx, |view, cx| {
                        let next = (view.section + step) % SECTIONS.len();
                        view.open_section(next, window, cx);
                        window.focus(&view.nav[next], cx);
                    });
                })
                .child(text(SharedString::from(format!("{id}-name")), name))
                .children(kit::focus_ring(&focus, 0.0, kit::Look::Rest, window, cx))
        });
        div()
            .id("sections")
            .role(Role::Navigation)
            .aria_label("Sections")
            .flex()
            .flex_none()
            .flex_col()
            .w(px(size::SIDEBAR_WIDTH))
            .border_r(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .pt(px(size::SPACE_3))
                    .pb(px(size::SPACE_1))
                    .child(
                        div()
                            .px(px(size::SPACE_4))
                            .pb(px(size::SPACE_1))
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION_STRONG)
                            .child(text("sections-label", "SETTINGS")),
                    )
                    .children(items),
            )
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let name = SECTIONS[self.section].name;
        let not_saved = self.model.read(cx).config_not_saved(cx);
        let section = self.section_view(window, cx);
        let sidebar = self.sidebar(window, cx);
        let group = div()
            .id("settings-group")
            .role(Role::Group)
            .aria_label(name)
            .flex()
            .flex_col()
            .max_w(px(size::SETTINGS_MAX_WIDTH))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(size::SPACE_3))
                    .h(px(40.0))
                    .child(
                        div()
                            .text_color(c.text)
                            .type_style(font::CAPTION_STRONG)
                            .child(text("section-title", name.to_uppercase())),
                    )
                    .child(div().flex_1().h(px(size::LINE)).bg(c.stroke)),
            )
            .when(not_saved, |el| {
                el.child(
                    InfoBar::new("not-saved", MarkKind::Error, "Settings not saved")
                        .detail(self.config_path.clone().unwrap_or_default())
                        .tip("fn8 cannot write the settings file."),
                )
            })
            .child(section);
        screen_root("Settings", &self.focus)
            .flex()
            .child(sidebar)
            .child(
                div().flex().flex_1().min_w_0().child(
                    ScrollArea::new("settings-pane").track(&self.pane).child(
                        div()
                            .px(px(size::SPACE_6))
                            .py(px(size::SPACE_2))
                            .child(group),
                    ),
                ),
            )
    }
}

/// One row of a section (`.setting`): the name with its help glyph at the left, the control
/// at the right.
pub fn row(id: &str, name: &str, tip: &str, control: impl IntoElement, cx: &App) -> AnyElement {
    let c = theme(cx).colors;
    div()
        .id(SharedString::from(format!("row-{id}")))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(size::SPACE_6))
        .min_h(px(44.0))
        .py(px(6.0))
        .border_b(px(size::LINE))
        .border_color(c.stroke)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_2))
                .child(text(
                    SharedString::from(format!("row-{id}-name")),
                    name.to_owned(),
                ))
                .child(Help::new(
                    SharedString::from(format!("row-{id}-help")),
                    name.to_owned(),
                    tip.to_owned(),
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap(px(6.0))
                .min_w_0()
                .child(control),
        )
        .into_any_element()
}
