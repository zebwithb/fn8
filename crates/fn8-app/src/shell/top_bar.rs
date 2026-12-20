//! The top bar (`.topbar`, `TopBar.svelte`, `design/v2/spec.md` sections 3.2, 17 and 21): `fn8`,
//! the tabs of the screens, the recorder status with `Start` when the recorder does not run,
//! and the 3 cells `Off`, `Auto`, `On` of the buffer. The first run shows `fn8` and `Setup`
//! only. The texts of the status come from `fn8_view::buffer`.

use fn8_types::config::BufferMode;
use fn8_view::buffer::{BufferState, BufferView, MODES, Source, buffer_view};
use fn8_view::highlights::{StatusSign, StatusSignDetect, status_sign};
use gpui::{
    App, Context, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use super::{AppView, Route, SCREENS, ScreenId};
use crate::icons::IconName;
use crate::kit::{
    Button, Icon, KindTag, Look, Mark, MarkKind, Segment, Segmented, StyleExt as _, data,
    focus_ring, text, use_focus,
};
use crate::model::{AppModel, PartKind};
use crate::theme::{font, size, theme};

/// The 3 cells of the top bar and of the tray menu, in this order, with their tooltips.
pub fn modes() -> Vec<Segment<BufferMode>> {
    MODES
        .iter()
        .map(|mode| Segment::new(mode.value, mode.label).title(mode.title))
        .collect()
}

/// The text of a recorder that starts again (spec section 21.7 rule 8).
const RESTARTING: &str = "fn8 starts the recorder again.";

/// What the recorder status of the top bar shows: the bar draws again only when this changes
/// (a status event or a change of the config that changes nothing here draws nothing).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    /// The status and its cells (`None`: no status read yet).
    view: Option<BufferView>,
    /// The recorder starts again (`Restarting`).
    restarts: bool,
    /// The tag of the highlights while a game records (`statusSign` of `TopBar.svelte`).
    sign: Option<StatusSign>,
    /// The name of the game that records: it gets the ellipsis, the tag never does.
    game: Option<String>,
}

impl Shown {
    /// What the top bar shows for the status and the config of `model`.
    fn of(model: &AppModel, cx: &App) -> Self {
        let status = model.status(cx);
        let view = status.map(|status| buffer_view(status, model.config(cx)));
        let recording = status.flatten();
        let game = view
            .as_ref()
            .filter(|view| {
                view.source == Some(Source::Game) && view.state == Some(BufferState::Buffering)
            })
            .and_then(|_| recording.and_then(|status| status.game.clone()));
        Self {
            view,
            restarts: model.recorder_restarts(cx),
            sign: status_sign(recording),
            game,
        }
    }
}

/// The top bar of the window.
pub struct TopBar {
    model: Entity<AppModel>,
    app: WeakEntity<AppView>,
    active: ScreenId,
    demo: bool,
    shown: Shown,
    /// The count of the draws of the bar (the tests of its redraws).
    draws: u32,
    _subscriptions: Vec<Subscription>,
}

impl TopBar {
    /// The top bar of `model`. `demo`: it has the tab `Kit`.
    pub fn new(
        model: Entity<AppModel>,
        app: WeakEntity<AppView>,
        demo: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = [PartKind::Status, PartKind::Config]
            .into_iter()
            .map(|kind| AppModel::observe(&model, kind, cx, |this: &mut Self, cx| this.follow(cx)))
            .collect();
        let shown = Shown::of(model.read(cx), cx);
        Self {
            model,
            app,
            active: ScreenId::Library,
            demo,
            shown,
            draws: 0,
            _subscriptions: subscriptions,
        }
    }

    /// The status or the config changed: draw again only for a change that the bar shows.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let shown = Shown::of(self.model.read(cx), cx);
        if shown != self.shown {
            self.shown = shown;
            cx.notify();
        }
    }

    /// The count of the draws of the bar.
    pub fn draws(&self) -> u32 {
        self.draws
    }

    /// The screen of the selected tab.
    pub fn set_active(&mut self, active: ScreenId, cx: &mut Context<Self>) {
        if self.active != active {
            self.active = active;
            cx.notify();
        }
    }

    fn tabs(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let c = theme(cx).colors;
        let mut tabs = Vec::new();
        for screen in SCREENS {
            let Some(label) = screen.tab else {
                continue;
            };
            if screen.demo_only && !self.demo {
                continue;
            }
            let current = self.active == screen.id;
            let app = self.app.clone();
            let id = screen.id;
            let element_id = ElementId::Name(format!("tab-{}", label.to_lowercase()).into());
            let focus = use_focus(&element_id, window, cx);
            let ring = focus_ring(&focus, 0.0, Look::Rest, window, cx);
            tabs.push(
                div()
                    .id(element_id.clone())
                    .debug_selector(|| element_id.to_string())
                    .track_focus(&focus.tab_stop(true))
                    .role(Role::Link)
                    .aria_label(label)
                    .aria_selected(current)
                    .flex()
                    .items_center()
                    .px(px(size::SPACE_4))
                    .border_r(px(size::LINE))
                    .border_color(c.stroke)
                    .relative()
                    .cursor_pointer()
                    .map(|el| {
                        if current {
                            el.text_color(c.text).font_weight(FontWeight::BOLD)
                        } else {
                            el.text_color(c.text_secondary)
                                .hover(|s| s.bg(c.surface_hover).text_color(c.text))
                        }
                    })
                    .when_some(screen.key_hint, |el, hint| {
                        let title = SharedString::from(format!("{label} ({hint})"));
                        el.tooltip(move |_, cx| crate::kit::tip_view(title.clone(), cx))
                    })
                    .on_click(move |_, window, cx| {
                        app.update(cx, |app, cx| app.navigate(Route::of(id), window, cx))
                            .ok();
                    })
                    .child(text(
                        SharedString::from(format!("tab-{}-label", label.to_lowercase())),
                        label,
                    ))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(size::LINE_STRONG))
                            .when(current, |el| el.bg(c.text)),
                    )
                    .children(ring)
                    .into_any_element(),
            );
        }
        tabs
    }

    fn status(&self, shown: &Shown, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let view = shown.view.as_ref()?;
        let c = theme(cx).colors;
        let absent = view.state.is_none();
        let restarting = absent && shown.restarts;
        let full: SharedString = if restarting {
            RESTARTING.into()
        } else {
            format!("{}{}", view.full, shown.sign.map_or("", |sign| sign.suffix)).into()
        };
        let model = self.model.clone();
        let status = div()
            .id("buffer-status")
            .role(Role::Status)
            .aria_label(full.clone())
            .flex()
            .items_center()
            .gap(px(size::SPACE_2))
            .min_w_0()
            .px(px(size::SPACE_4))
            .whitespace_nowrap()
            .text_color(if view.error { c.text } else { c.text_secondary })
            .when(view.error, |el| el.font_weight(FontWeight::BOLD))
            .tooltip(move |_, cx| crate::kit::tip_view(full.clone(), cx));
        if restarting {
            // The recorder restarts (the tray item Restart, an update): no Start.
            return Some(
                status
                    .child(Mark::new("status-wait", MarkKind::Wait))
                    .child(text("status-text", "Restarting"))
                    .into_any_element(),
            );
        }
        let status = match view.icon {
            Some(name) => status.child(Icon::new(IconName::from(name), c.text)),
            None => status.child(Mark::new("status-wait", MarkKind::Wait)),
        };
        let rest = shown
            .game
            .as_deref()
            .and_then(|game| view.text.strip_prefix(game).map(|rest| (game, rest)));
        let status = status
            .when(view.desktop_tag, |el| {
                el.child(KindTag::new("status-desktop", "Desktop"))
            })
            .map(|el| match rest {
                // `.status-text`: the name of the game gets "…" in a narrow top bar, and the
                // rest of the data and the tag keep their width.
                Some((game, rest)) => el.child(
                    div()
                        .flex()
                        .min_w_0()
                        .child(
                            div()
                                .debug_selector(|| "status-game-box".into())
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(data("status-game", game.to_owned())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .child(data("status-text", rest.to_owned())),
                        ),
                ),
                None if view.text.is_empty() => el,
                None if view.data => el.child(data("status-text", view.text.clone())),
                None => el.child(text("status-text", view.text.clone())),
            })
            .when(
                shown
                    .sign
                    .is_some_and(|sign| sign.detect == StatusSignDetect::Lost),
                |el| el.child(Mark::new("status-lost", MarkKind::Warning)),
            )
            .when_some(shown.sign, |el, sign| {
                el.child(highlight_tag(sign.detect, cx))
            })
            .when(absent, |el| {
                el.child(Button::new("start", "Start").on_click(move |_, _, cx| {
                    model.update(cx, |model, cx| model.launch_recorder(cx));
                }))
            });
        Some(status.into_any_element())
    }
}

/// The tag of the highlights at the end of the status (`.highlight-tag`, spec section 20.6):
/// the look of `.kind-tag` in the text color.
fn highlight_tag(detect: StatusSignDetect, cx: &App) -> gpui::AnyElement {
    let c = theme(cx).colors;
    let word = match detect {
        StatusSignDetect::Watching => "HIGHLIGHTS",
        StatusSignDetect::Lost => "NO DETECTION",
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(16.0))
        .px(px(size::SPACE_1))
        .border(px(size::LINE))
        .border_color(c.stroke_control)
        .text_color(c.text)
        .type_style(font::CAPTION_STRONG)
        .child(text("status-highlights", word))
        .into_any_element()
}

impl Render for TopBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draws += 1;
        let c = theme(cx).colors;
        // `.status` has `flex-shrink: 1000` in the web page: the status alone gives way in a
        // narrow bar. The brand, the tabs and the buffer switch keep their width.
        let brand = div()
            .debug_selector(|| "topbar-brand".into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(56.0))
            .bg(c.inv)
            .text_color(c.on_inv)
            .type_style(font::BODY_STRONG)
            .child(text("brand", "fn8"));
        let bar = div()
            .id("topbar")
            .debug_selector(|| "topbar".into())
            .w_full()
            .flex()
            .flex_none()
            .items_stretch()
            .h(px(size::TOPBAR_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(brand);
        if self.active == ScreenId::Setup {
            return bar.child(
                div()
                    .flex()
                    .items_center()
                    .px(px(size::SPACE_4))
                    .text_color(c.text)
                    .type_style(font::BODY_STRONG)
                    .child(text("topbar-title", "Setup")),
            );
        }
        let tabs = self.tabs(window, cx);
        let shown = self.shown.clone();
        let status = self.status(&shown, cx);
        let mode = shown.view.as_ref().and_then(|view| view.mode);
        let mode_model = self.model.clone();
        bar.child(
            div()
                .id("tabs")
                .flex_none()
                .role(Role::Navigation)
                .aria_label("Screens")
                .flex()
                .children(tabs),
        )
        .child(div().flex_1().min_w_0())
        .children(status)
        .child(
            div()
                .debug_selector(|| "topbar-buffer".into())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(size::SPACE_2))
                .pr(px(size::SPACE_4))
                .child(text("buffer-label", "Buffer"))
                .child(
                    Segmented::new("buffer-mode", "Buffer", modes(), mode)
                        .disabled(mode.is_none())
                        .on_change(move |mode, _, cx| {
                            let mode = *mode;
                            mode_model.update(cx, |model, cx| model.set_buffer_mode(mode, cx));
                        }),
                ),
        )
    }
}
