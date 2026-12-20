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
//! section that it shows or hides, so a mic meter runs only while its section shows;
//! [`Section::left`] tells each built section that the user left Settings. The state of the
//! key rows that 2 sections share is 1 entity of the frame ([`KeyRowsState`],
//! [`Section::key_rows`]).
//!
//! The keys of a section (`A`, `/`, Ctrl+F, Ctrl+Z of Games; Ctrl+Z of Subtitles) come to
//! [`Section::key`] while the section shows, also with the focus in the list of the sections;
//! the Keys list shows [`Section::KEYS`]. 2 sections may take the same key: only the shown
//! one gets it. A section with a list that scrolls by itself at the full height of the pane
//! (Games, `Settings.svelte` line 634) sets [`Section::FILL`] and puts its list into
//! [`fill_list`]. [`use_sections`] lets a test show its own sections.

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

use fn8_view::format::KeyRole;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, prelude::FluentBuilder as _, px,
};

pub use app::AppSection;
pub use audio::AudioSection;
pub use capture::CaptureSection;
pub use clip::ClipSection;
pub use games::GamesSection;
pub use highlights::HighlightsSection;
pub use save::{KeyNotice, SaveSection};
pub use storage::StorageSection;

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
    /// The keys of the Keys list while the section shows (key, action), for example
    /// `GAMES_KEYS` of `GamesSection.svelte`; `None`: the keys of Settings.
    const KEYS: Option<&'static [(&'static str, &'static str)]> = None;

    /// The section fills the pane (`settings-pane--fill`): the root of the section
    /// (`.flex().flex_col().flex_1()`) takes the height below the title down to the status bar,
    /// and its list goes into [`fill_list`] (at least [`FILL_LIST_MIN_HEIGHT`], with its own
    /// [`crate::kit::ScrollArea`]). In a window too low for that, the pane scrolls.
    const FILL: bool = false;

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

    /// The user left Settings (another screen shows), after [`Self::shown`] with `false`.
    /// Each section that Settings built hears it once for each leave, also a section that
    /// did not show: Svelte loses the state of the screen then (`Settings.svelte` unmounts),
    /// so a kept section clears its notices, its open menus and its flags here. A section
    /// that only hid (another section opened) does not hear it. The default does nothing.
    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = (window, cx);
    }

    /// The state of the key rows that the sections share ([`KeyRowsState`]: 1 key test at a
    /// time for the save key, the long key, the mark key and push to talk, and the last notice
    /// of each row), right after [`Self::new`]. The section keeps the entity and observes it. The
    /// default does nothing.
    fn key_rows(&mut self, rows: Entity<KeyRowsState>, cx: &mut Context<Self>) {
        let _ = (rows, cx);
    }

    /// A key down while the section shows and the focus is in Settings (the section, its
    /// list), after each control and each binding had it: `true` takes the key (a window key
    /// of `GamesSection.svelte` line 333). `typing`: a text input has the focus, as `typing`
    /// of the Svelte handlers (a text input took its own keys first: Ctrl+Z there is its
    /// undo). It does not come while the Keys list or the queue is open, or while a menu has
    /// the focus. The default takes nothing.
    fn key(
        &mut self,
        event: &KeyDownEvent,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let _ = (event, typing, window, cx);
        false
    }
}

/// Builds the view of a section with the shared state of the key rows.
type BuildSection = fn(
    &Entity<AppModel>,
    &Entity<AppView>,
    &Entity<KeyRowsState>,
    &mut Window,
    &mut App,
) -> AnyView;
/// Gives an order to the view of a section.
type OrderSection = fn(&AnyView, SectionOrder, &mut Window, &mut App);
/// Tells the view of a section that it shows or hides.
type ShowSection = fn(&AnyView, bool, &mut Window, &mut App);
/// Tells the view of a section that the user left Settings.
type LeftSection = fn(&AnyView, &mut Window, &mut App);
/// Gives a key to the view of a section.
type KeySection = fn(&AnyView, &KeyDownEvent, bool, &mut Window, &mut App) -> bool;

/// One section of Settings.
#[derive(Clone, Copy)]
pub struct SectionEntry {
    /// The name in the list, for example `PC check`.
    pub name: &'static str,
    /// The keys of the Keys list while the section shows ([`Section::KEYS`]).
    pub keys: Option<&'static [(&'static str, &'static str)]>,
    /// The section fills the pane ([`Section::FILL`]).
    pub fill: bool,
    build: BuildSection,
    order: OrderSection,
    shown: ShowSection,
    left: LeftSection,
    key: KeySection,
}

impl SectionEntry {
    /// The entry of the section view `V` with the name `name`.
    pub const fn of<V: Section>(name: &'static str) -> Self {
        Self {
            name,
            keys: V::KEYS,
            fill: V::FILL,
            build: build_section::<V>,
            order: order_section::<V>,
            shown: show_section::<V>,
            left: left_section::<V>,
            key: key_section::<V>,
        }
    }
}

fn build_section<V: Section>(
    model: &Entity<AppModel>,
    app: &Entity<AppView>,
    rows: &Entity<KeyRowsState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let (model, app, rows) = (model.clone(), app.clone(), rows.clone());
    cx.new(|cx| {
        let mut view = V::new(model, app, window, cx);
        view.key_rows(rows, cx);
        view
    })
    .into()
}

fn left_section<V: Section>(view: &AnyView, window: &mut Window, cx: &mut App) {
    if let Ok(view) = view.clone().downcast::<V>() {
        view.update(cx, |view, cx| view.left(window, cx));
    }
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

fn key_section<V: Section>(
    view: &AnyView,
    event: &KeyDownEvent,
    typing: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    view.clone()
        .downcast::<V>()
        .is_ok_and(|view| view.update(cx, |view, cx| view.key(event, typing, window, cx)))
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
    index_in(SECTIONS, slug_name)
}

/// The index of the section of `slug` in `list`, else the first.
fn index_in(list: &[SectionEntry], slug_name: Option<&str>) -> usize {
    slug_name
        .and_then(|wanted| list.iter().position(|entry| slug(entry.name) == wanted))
        .unwrap_or(0)
}

/// The sections that a test shows in Settings ([`use_sections`]).
struct SectionList(&'static [SectionEntry]);

impl gpui::Global for SectionList {}

/// A test shows the sections of `sections` in Settings in place of [`SECTIONS`]: a seam for
/// the tests of the base (the keys of a section, its Keys list, the fill layout) with test
/// sections. Call it before Settings opens. The app never calls it.
pub fn use_sections(sections: &'static [SectionEntry], cx: &mut App) {
    cx.set_global(SectionList(sections));
}

/// The least height of the list of a [`Section::FILL`] section (`components.css` line 2510:
/// `.settings-group--fill > .game-list { min-height: 160px }`). In a window too low for it
/// the pane scrolls.
pub const FILL_LIST_MIN_HEIGHT: f32 = 160.0;

/// The box of the list of a [`Section::FILL`] section: it takes the height that the rows above
/// it leave down to the status bar, and at least [`FILL_LIST_MIN_HEIGHT`]. Put the list in it
/// in a [`ScrollArea`], so it scrolls by itself. The list lies in the box (`absolute`), so its
/// rows never make the box higher.
pub fn fill_list(list: impl IntoElement) -> gpui::Div {
    div()
        .relative()
        .flex_grow_1()
        .flex_shrink_0()
        .h(px(FILL_LIST_MIN_HEIGHT))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .child(list),
        )
}

/// The state of the key rows of Save and Audio together (`testing` and `notices` of
/// `Settings.svelte`): 1 key test at a time for the save key, the long key, the mark key and
/// push to talk, and the last notice of each row. Settings holds 1 entity and gives it to each section
/// ([`Section::key_rows`]). A leave of Settings clears the notices, and a test that ends after
/// the leave shows no notice ([`KeyRowsState::visit`]). A test that runs stays `testing`
/// until its end, also after a leave: 2 key tests never run at once.
#[derive(Debug, Default)]
pub struct KeyRowsState {
    testing: Option<KeyRole>,
    notices: HashMap<KeyRole, KeyNotice>,
    visit: u64,
}

impl KeyRowsState {
    /// The row whose key test runs.
    pub fn testing(&self) -> Option<KeyRole> {
        self.testing
    }

    /// The last notice of the row `role`.
    pub fn notice(&self, role: KeyRole) -> Option<&KeyNotice> {
        self.notices.get(&role)
    }

    /// The count of the leaves of Settings.
    pub fn visit(&self) -> u64 {
        self.visit
    }

    /// The key test of `role` starts: its notice goes. `None` while a test of any row runs
    /// (nothing changes then); else the visit to give [`Self::end`].
    pub fn start(&mut self, role: KeyRole, cx: &mut Context<Self>) -> Option<u64> {
        if self.testing.is_some() {
            return None;
        }
        self.testing = Some(role);
        self.notices.remove(&role);
        cx.notify();
        Some(self.visit)
    }

    /// The key test of `role` that started in `visit` ended with `notice` (`None`: no notice,
    /// for example a failed call). A notice of a test that ends after a leave does not show.
    pub fn end(
        &mut self,
        role: KeyRole,
        visit: u64,
        notice: Option<KeyNotice>,
        cx: &mut Context<Self>,
    ) {
        self.testing = None;
        if let Some(notice) = notice
            && visit == self.visit
        {
            self.notices.insert(role, notice);
        }
        cx.notify();
    }

    /// Set the notice of the row `role` (`notices[role] = ..` of `Settings.svelte`: `Same key`,
    /// `Game key`, `Key not permitted`), or clear it (`None`: a good pick, `Off`). A test that
    /// runs goes on.
    pub fn set_notice(&mut self, role: KeyRole, notice: Option<KeyNotice>, cx: &mut Context<Self>) {
        let changed = match notice {
            Some(notice) => self.notices.insert(role, notice.clone()).as_ref() != Some(&notice),
            None => self.notices.remove(&role).is_some(),
        };
        if changed {
            cx.notify();
        }
    }

    /// A recorder starts to listen: the notice of each key row goes (`listen` of
    /// `Settings.svelte`).
    pub fn clear_notices(&mut self, cx: &mut Context<Self>) {
        if !self.notices.is_empty() {
            self.notices.clear();
            cx.notify();
        }
    }

    /// The user left Settings: the notices go.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.visit += 1;
        if !self.notices.is_empty() {
            self.notices.clear();
            cx.notify();
        }
    }
}

/// The Settings screen.
pub struct SettingsView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    /// The sections: [`SECTIONS`], or the list of a test ([`use_sections`]).
    list: &'static [SectionEntry],
    focus: FocusHandle,
    section: usize,
    sections: HashMap<usize, AnyView>,
    /// The section that was told that it shows ([`Section::shown`]).
    showing: Option<usize>,
    nav: Vec<FocusHandle>,
    /// The scroll position of the pane: it outlives a change of the screen.
    pane: ScrollHandle,
    config_path: Option<SharedString>,
    /// The state of the key rows that the sections share.
    key_rows: Entity<KeyRowsState>,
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
        let list = cx
            .try_global::<SectionList>()
            .map_or(SECTIONS, |sections| sections.0);
        let observe = AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify());
        // The version of the installed app (`version.json`, `Settings.svelte` line 1297: `fn8
        // {info?.version}`) is the data item of the status bar; the config file is the detail of
        // `Settings not saved`.
        let info = model.read(cx).call(cx, |app| app.app_info());
        cx.spawn(async move |this, cx| {
            let info = info.await;
            this.update(cx, |view, cx| {
                view.config_path = info
                    .config_path
                    .map(|path| path.display().to_string().into());
                view.model.update(cx, |model, cx| {
                    let version = format!("fn8 {}", info.version);
                    model.set_screen_data(ScreenId::Settings, Some(version.into()), cx);
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            model,
            app,
            list,
            focus,
            section: 0,
            sections: HashMap::new(),
            showing: None,
            nav: list
                .iter()
                .enumerate()
                .map(|(index, _)| cx.focus_handle().tab_stop(index == 0))
                .collect(),
            pane: ScrollHandle::new(),
            config_path: None,
            key_rows: cx.new(|_| KeyRowsState::default()),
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
        let index = index_in(self.list, section.as_deref());
        self.select(index, window, cx);
        self.show(Some(index), window, cx);
        let orders = [(*test, SectionOrder::Test), (*change, SectionOrder::Change)];
        let view = self.section_view(window, cx);
        for (asked, order) in orders {
            if asked {
                (self.list[index].order)(&view, order, window, cx);
            }
        }
    }

    fn left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(None, window, cx);
        let mut built: Vec<(usize, AnyView)> = self
            .sections
            .iter()
            .map(|(index, view)| (*index, view.clone()))
            .collect();
        built.sort_by_key(|(index, _)| *index);
        for (index, view) in built {
            (self.list[index].left)(&view, window, cx);
        }
        self.key_rows.update(cx, |rows, cx| rows.leave(cx));
    }
}

impl SettingsView {
    /// The open section.
    pub fn section(&self) -> &'static str {
        self.list[self.section].name
    }

    /// The view of the section `name`, once Settings built it.
    pub fn section_of(&self, name: &str) -> Option<&AnyView> {
        let index = self.list.iter().position(|entry| entry.name == name)?;
        self.sections.get(&index)
    }

    /// The state of the key rows that the sections share ([`KeyRowsState`]).
    pub fn key_rows(&self) -> &Entity<KeyRowsState> {
        &self.key_rows
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let index = index % self.list.len();
        self.nav[self.section] = self.nav[self.section].clone().tab_stop(false);
        self.section = index;
        self.nav[index] = self.nav[index].clone().tab_stop(true);
        self.section_view(window, cx);
        // The Keys list shows the keys of the shown section.
        let keys = self.list[index].keys.map(|keys| {
            keys.iter()
                .map(|(key, action)| ((*key).into(), (*action).into()))
                .collect()
        });
        self.model.update(cx, |model, cx| {
            model.set_screen_keys(ScreenId::Settings, keys, cx)
        });
        cx.notify();
    }

    /// A key that no control and no binding took: the hook of the shown section
    /// ([`Section::key`]), not while a popup of the shell is open or a menu has the focus.
    fn section_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing != Some(self.section) {
            return;
        }
        let popups = self.model.read(cx).popups(cx);
        let stack = window.context_stack();
        if popups.keys || popups.queue || stack.iter().any(|c| c.contains(kit::KEY_CAPTURE)) {
            return;
        }
        let typing = stack.iter().any(|c| c.contains("TextInput"));
        let Some(view) = self.sections.get(&self.section).cloned() else {
            return;
        };
        if (self.list[self.section].key)(&view, event, typing, window, cx) {
            cx.stop_propagation();
        }
    }

    /// Tell the sections that `index` shows (`None`: no section shows).
    fn show(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing == index {
            return;
        }
        if let Some(old) = self.showing
            && let Some(view) = self.sections.get(&old).cloned()
        {
            (self.list[old].shown)(&view, false, window, cx);
        }
        self.showing = index;
        if let Some(new) = index
            && let Some(view) = self.sections.get(&new).cloned()
        {
            (self.list[new].shown)(&view, true, window, cx);
        }
    }

    /// Open the section at `index` (a click or an arrow key in the list).
    pub fn open_section(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select(index, window, cx);
        self.show(Some(self.section), window, cx);
        let slug = SharedString::from(slug(self.list[self.section].name));
        self.app
            .update(cx, |app, _| app.keep_settings_section(slug));
    }

    /// The view of the open section: built the first time, then kept.
    fn section_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyView {
        if let Some(view) = self.sections.get(&self.section) {
            return view.clone();
        }
        let view =
            (self.list[self.section].build)(&self.model, &self.app, &self.key_rows, window, cx);
        self.sections.insert(self.section, view.clone());
        view
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let count = self.list.len();
        let items = self.list.iter().enumerate().map(|(index, entry)| {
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
                        Some("up") => count - 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    keys.update(cx, |view, cx| {
                        let next = (view.section + step) % count;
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
        let on_key = cx.listener(Self::section_key);
        let c = theme(cx).colors;
        let name = self.list[self.section].name;
        let fill = self.list[self.section].fill;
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
            // `settings-group--fill`: the section takes the height below the title, and no
            // less than its content (the list at its least height).
            .when(fill, |el| el.flex_1())
            .child(
                div()
                    .flex()
                    .flex_none()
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
        // `settings-pane--fill` (`components.css` lines 2425 to 2440): the body is at least as
        // high as the pane, so the section fills it down to the status bar; in a window too
        // low for the list at its least height the pane scrolls, as without the fill.
        let body = div()
            .px(px(size::SPACE_6))
            .py(px(size::SPACE_2))
            .when(fill, |el| el.flex().flex_col().min_h_full());
        let pane = div().flex().flex_1().min_w_0().child(
            ScrollArea::new("settings-pane")
                .track(&self.pane)
                .child(body.child(group)),
        );
        screen_root("Settings", &self.focus)
            .flex()
            .on_key_down(on_key)
            .child(sidebar)
            .child(pane)
    }
}

/// The help glyph of a [`row_with`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowHelp<'a> {
    /// No help glyph (a row of `GamesSection.svelte` with no tip).
    None,
    /// A help glyph with this tip below it.
    Tip(&'a str),
    /// A help glyph with this tip above it (`up` of the Svelte `row`: a row at the bottom of
    /// the pane).
    Up(&'a str),
    /// A help glyph with this tip below it and the focus handle of the section
    /// (`Help::with_focus`): the section opens the tip from code with
    /// `window.focus(&handle, cx)` (`Reads`, `HighlightsSection.svelte` line 53).
    Focus(&'a str, &'a FocusHandle),
}

/// One row of a section (`.setting`): the name with its help glyph at the left, the control
/// at the right.
pub fn row(id: &str, name: &str, tip: &str, control: impl IntoElement, cx: &App) -> AnyElement {
    row_with(id, name, RowHelp::Tip(tip), control, cx)
}

/// [`row`] with no help glyph, or with a tip that opens upward ([`RowHelp`]).
pub fn row_with(
    id: &str,
    name: &str,
    help: RowHelp<'_>,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let c = theme(cx).colors;
    let glyph = match help {
        RowHelp::None => None,
        RowHelp::Tip(tip) | RowHelp::Up(tip) | RowHelp::Focus(tip, _) => {
            let glyph = Help::new(
                SharedString::from(format!("row-{id}-help")),
                name.to_owned(),
                tip.to_owned(),
            );
            Some(match help {
                RowHelp::Up(_) => glyph.up(),
                RowHelp::Focus(_, focus) => glyph.with_focus(focus.clone()),
                _ => glyph,
            })
        }
    };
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
                .children(glyph),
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

/// An info bar or the update bar between 2 rows of a section, with the gap of a section:
/// 8 px above and below (`.settings-group > .infobar` of `components.css`). `id` is its debug
/// selector.
pub fn spaced_bar(id: impl Into<String>, bar: impl IntoElement) -> Div {
    let id: String = id.into();
    div().debug_selector(|| id).my(px(size::SPACE_2)).child(bar)
}

/// The app of a test of a section file on a quiet model of the sample mock
/// ([`crate::model::quiet_sample_app`]): the test names no item of `fn8_ui`, so the source
/// check of the gate passes. The test module of a package reaches the 5 sections with no
/// public slot of their own through the `pub use` lines above.
#[cfg(test)]
pub(crate) mod test_app {
    use fn8_types::config::Config;
    use gpui::{AppContext as _, Entity, Render, TestAppContext, VisualTestContext};

    use crate::model::{AppModel, Startup, quiet_sample_app};
    use crate::screens::settings::SettingsView;
    use crate::shell::{AppView, Route, ScreenId};

    /// The window of the app on a quiet model at Settings > `slug`, with the config changed by
    /// `change` before the window opens, the model, and the view of the section `name` of type
    /// `S`.
    pub(crate) fn section_with<'a, S: Render>(
        cx: &'a mut TestAppContext,
        slug: &str,
        name: &str,
        change: impl FnOnce(&mut Config),
    ) -> (&'a mut VisualTestContext, Entity<AppModel>, Entity<S>) {
        // A test must not follow the setting "Animation effects" of the PC that runs it.
        crate::shell::pin_windows_motion(Some(false));
        cx.update(|cx| {
            crate::kit::init(cx);
            crate::shell::init(cx);
            cx.set_reduce_motion(true);
        });
        let model = cx.new(|cx| AppModel::new(quiet_sample_app(), Startup::Quiet, cx));
        cx.run_until_parked();
        model.update(cx, |model, cx| model.update_config(change, cx));
        cx.run_until_parked();
        let route = Route::settings(Some(slug));
        let view_model = model.clone();
        let (view, cx) = cx
            .add_window_view(move |window, cx| AppView::new(view_model, route, false, window, cx));
        cx.run_until_parked();
        let section = view
            .read_with(cx, |view, cx| {
                view.screen_view(ScreenId::Settings)
                    .cloned()
                    .and_then(|settings| settings.downcast::<SettingsView>().ok())
                    .and_then(|settings| settings.read(cx).section_of(name).cloned())
            })
            .expect("the section")
            .downcast::<S>()
            .expect("the type of the section");
        (cx, model, section)
    }

    #[gpui::test]
    fn a_section_with_no_slot_of_its_own_opens_on_the_sample_app(cx: &mut TestAppContext) {
        use crate::screens::settings::HighlightsSection;
        let (cx, model, _) =
            section_with::<HighlightsSection>(cx, "highlights", "Highlights", |config| {
                config.highlights.cap_bytes = 2_000_000_000;
            });
        let cap = model.read_with(cx, |model, cx| {
            model.config(cx).map(|config| config.highlights.cap_bytes)
        });
        assert_eq!(cap, Some(2_000_000_000), "the change reached the model");
    }
}
