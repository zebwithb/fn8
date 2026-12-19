//! The top bar (`.topbar`, `TopBar.svelte`, `design/v2/spec.md` sections 3.2, 17 and 21): `fn8`,
//! the tabs of the screens, the recorder status with `Start` when the recorder does not run,
//! and the 3 cells `Off`, `Auto`, `On` of the buffer. The first run shows `fn8` and `Setup`
//! only. The texts of the status come from `fn8_view::buffer`.

use fn8_types::config::BufferMode;
use fn8_view::buffer::{BufferView, MODES, buffer_view};
use fn8_view::icon::Icon as ViewIcon;
use gpui::{
    Context, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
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

/// The symbol of the app for a symbol of the view logic.
fn icon(icon: ViewIcon) -> IconName {
    match icon {
        ViewIcon::StateOff => IconName::StateOff,
        ViewIcon::StateAuto => IconName::StateAuto,
        ViewIcon::StateBuffering => IconName::StateBuffering,
        ViewIcon::StateSaving => IconName::StateSaving,
        ViewIcon::StateError => IconName::StateError,
        ViewIcon::Bang => IconName::Bang,
        ViewIcon::Info => IconName::Info,
    }
}

/// The text of a recorder that starts again (spec section 21.7 rule 8).
const RESTARTING: &str = "fn8 starts the recorder again.";

/// The top bar of the window.
pub struct TopBar {
    model: Entity<AppModel>,
    app: WeakEntity<AppView>,
    active: ScreenId,
    demo: bool,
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
        let subscriptions = vec![
            AppModel::observe(&model, PartKind::Status, cx, |_, cx| cx.notify()),
            AppModel::observe(&model, PartKind::Config, cx, |_, cx| cx.notify()),
        ];
        Self {
            model,
            app,
            active: ScreenId::Library,
            demo,
            _subscriptions: subscriptions,
        }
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

    fn status(
        &self,
        view: &BufferView,
        restarts: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme(cx).colors;
        let absent = view.state.is_none();
        let full: SharedString = if absent && restarts {
            RESTARTING.into()
        } else {
            view.full.clone().into()
        };
        let model = self.model.clone();
        div()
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
            .tooltip(move |_, cx| crate::kit::tip_view(full.clone(), cx))
            .map(|el| {
                if absent && restarts {
                    // The recorder restarts (the tray item Restart, an update): no Start.
                    return el
                        .child(Mark::new("status-wait", MarkKind::Wait))
                        .child(text("status-text", "Restarting"));
                }
                let el = match view.icon {
                    Some(name) => el.child(Icon::new(icon(name), c.text)),
                    None => el.child(Mark::new("status-wait", MarkKind::Wait)),
                };
                el.when(view.desktop_tag, |el| {
                    el.child(KindTag::new("status-desktop", "Desktop"))
                })
                .when(!view.text.is_empty(), |el| {
                    el.child(if view.data {
                        data("status-text", view.text.clone()).into_any_element()
                    } else {
                        text("status-text", view.text.clone()).into_any_element()
                    })
                })
                .when(absent, |el| {
                    el.child(Button::new("start", "Start").on_click(move |_, _, cx| {
                        model.update(cx, |model, cx| model.launch_recorder(cx));
                    }))
                })
            })
            .into_any_element()
    }
}

impl Render for TopBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme(cx).colors;
        let brand = div()
            .flex()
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
        let (view, restarts) = {
            let model = self.model.read(cx);
            let config = model.config(cx);
            let restarts = model.recorder_restarts(cx);
            (
                model.status(cx).map(|status| buffer_view(status, config)),
                restarts,
            )
        };
        let tabs = self.tabs(window, cx);
        let status = view.as_ref().map(|view| self.status(view, restarts, cx));
        let mode = view.as_ref().and_then(|view| view.mode);
        let mode_model = self.model.clone();
        bar.child(
            div()
                .id("tabs")
                .role(Role::Navigation)
                .aria_label("Screens")
                .flex()
                .children(tabs),
        )
        .child(div().flex_1().min_w_0())
        .children(status)
        .child(
            div()
                .flex()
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
