//! Settings (`design/v2/spec.md` section 7, `Settings.svelte`): one section at a time, one
//! row for each setting, a help glyph for each explanation. A change applies at once: the
//! config file is written on each change.
//!
//! # How a section joins
//!
//! A section is a function in its own file under `src/screens/settings/` that returns the
//! rows of the section ([`row`] for each one). It joins with 1 line: its entry in [`SECTIONS`]
//! gets `Some(the function)`. A section with `None` shows its name only.

mod capture;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::kit::{self, Help, InfoBar, KeysList, MarkKind, ScrollArea, StyleExt as _, data, text};
use crate::model::AppModel;
use crate::shell::{AppView, SETTINGS, ScreenEntry, StatusBar};
use crate::theme::{font, size, theme};

/// The entry of Settings in [`crate::shell::SCREENS`].
pub const ENTRY: ScreenEntry = ScreenEntry {
    id: SETTINGS,
    tab: Some("Settings"),
    key_hint: Some("Ctrl+,"),
    build,
};

/// The rows of one section: the model, the window, the app.
pub type SectionRows = fn(&Entity<AppModel>, &mut Window, &mut App) -> Vec<AnyElement>;

/// The sections of Settings, in the order of the list (spec sections 20.4 and 21.4), each
/// with the function of its rows once a package has ported it.
pub const SECTIONS: &[(&str, Option<SectionRows>)] = &[
    ("Clip", None),
    ("Capture", Some(capture::rows)),
    ("Audio", None),
    ("Save", None),
    ("Storage", None),
    ("Games", None),
    ("Highlights", None),
    ("Subtitles", None),
    ("PC check", None),
    ("App", None),
];

/// The keys of the Keys list of Settings.
const KEYS: [(&str, &str); 4] = [
    ("Tab", "Next"),
    ("Up/Down", "Section"),
    ("Q", "Queue"),
    ("Ctrl+1", "Library"),
];

/// The address part of a section: `pc-check` for `PC check`.
pub fn slug(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

/// The index of the section of `slug`, else `Clip`.
pub fn section_index(slug_name: Option<&str>) -> usize {
    slug_name
        .and_then(|wanted| SECTIONS.iter().position(|(name, _)| slug(name) == wanted))
        .unwrap_or(0)
}

fn build(
    model: &Entity<AppModel>,
    argument: Option<SharedString>,
    app: &Entity<AppView>,
    window: &mut Window,
    cx: &mut App,
) -> AnyView {
    let model = model.clone();
    let app = app.clone();
    cx.new(|cx| SettingsView::new(model, app, argument.as_deref(), window, cx))
        .into()
}

/// The Settings screen.
pub struct SettingsView {
    model: Entity<AppModel>,
    app: Entity<AppView>,
    section: usize,
    nav: Vec<FocusHandle>,
    config_path: Option<SharedString>,
    _observe: Subscription,
}

impl SettingsView {
    /// Settings on the section of `slug` (`None`: `Clip`).
    pub fn new(
        model: Entity<AppModel>,
        app: Entity<AppView>,
        slug: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe(&model, |_, _, cx| cx.notify());
        let path = model.read(cx).call(cx, |backend| Ok(backend.config_path()));
        cx.spawn(async move |this, cx| {
            if let Ok(Some(path)) = path.await {
                this.update(cx, |view, cx| {
                    view.config_path = Some(path.display().to_string().into());
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        Self {
            model,
            app,
            section: section_index(slug),
            nav: SECTIONS
                .iter()
                .enumerate()
                .map(|(index, _)| cx.focus_handle().tab_stop(index == section_index(slug)))
                .collect(),
            config_path: None,
            _observe: observe,
        }
    }

    /// The open section.
    pub fn section(&self) -> &'static str {
        SECTIONS[self.section].0
    }

    /// Open the section at `index`.
    pub fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        let index = index % SECTIONS.len();
        self.nav[self.section] = self.nav[self.section].clone().tab_stop(false);
        self.section = index;
        self.nav[index] = self.nav[index].clone().tab_stop(true);
        let slug = SharedString::from(slug(SECTIONS[index].0));
        self.app
            .update(cx, |app, _| app.keep_settings_section(slug));
        cx.notify();
    }

    fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let items = SECTIONS.iter().enumerate().map(|(index, (name, _))| {
            let current = index == self.section;
            let this = cx.entity();
            let keys = cx.entity();
            let focus = self.nav[index].clone();
            let id = SharedString::from(format!("section-{}", slug(name)));
            div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(Role::Link)
                .aria_label(*name)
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
                        el.border_color(crate::kit::transparent())
                            .text_color(c.text_secondary)
                            .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                    }
                })
                .on_click(move |_, _, cx| this.update(cx, |view, cx| view.open(index, cx)))
                .on_key_down(move |event, window, cx| {
                    let step = match kit::key(event) {
                        Some("down") => 1,
                        Some("up") => SECTIONS.len() - 1,
                        _ => return,
                    };
                    cx.stop_propagation();
                    keys.update(cx, |view, cx| {
                        let next = (view.section + step) % SECTIONS.len();
                        view.open(next, cx);
                        window.focus(&view.nav[next], cx);
                    });
                })
                .child(text(SharedString::from(format!("{id}-name")), *name))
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
        let (name, rows) = SECTIONS[self.section];
        let model = self.model.read(cx);
        let ready = model.config().is_some();
        let not_saved = model.config_not_saved();
        let keys_open = model.keys_open();
        let rows = match rows {
            Some(rows) if ready => rows(&self.model, window, cx),
            _ => Vec::new(),
        };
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
            .children(rows);
        div()
            .id("settings")
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().flex().flex_1().min_h_0().child(sidebar).child(
                    div().flex().flex_1().min_w_0().child(
                        ScrollArea::new("settings-pane").child(
                            div()
                                .px(px(size::SPACE_6))
                                .py(px(size::SPACE_2))
                                .child(group),
                        ),
                    ),
                ),
            )
            .when(keys_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .right(px(size::SPACE_2))
                        .bottom(px(size::STATUSBAR_HEIGHT + size::SPACE_2))
                        .child(KeysList::new(
                            "keys-list",
                            KEYS.iter()
                                .map(|(key, action)| ((*key).into(), (*action).into()))
                                .collect(),
                        )),
                )
            })
            .child(StatusBar::new(self.model.clone(), "Settings").data(data(
                "version",
                format!("fn8 {}", env!("CARGO_PKG_VERSION")),
            )))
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
