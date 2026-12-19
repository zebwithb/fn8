//! The top bar (`.topbar`): `fn8`, the tabs of the screens, the recorder status and the 3
//! cells `Off`, `Auto`, `On` of the buffer (`TopBar.svelte`, `design/v2/spec.md` sections
//! 3.2, 17 and 21).

use fn8_types::config::BufferMode;
use fn8_types::events::RecorderState;
use fn8_types::ipc::{BufferHealth, Status};
use gpui::{
    App, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{AppView, SCREENS};
use crate::icons::IconName;
use crate::kit::{
    Icon, Look, Mark, MarkKind, Segment, Segmented, StyleExt as _, data, focus_ring, text,
    use_focus,
};
use crate::model::AppModel;
use crate::theme::{font, size, theme};

/// The 3 cells of the top bar and of the tray menu, in this order, with their tooltips.
pub fn modes() -> Vec<Segment<BufferMode>> {
    vec![
        Segment::new(BufferMode::Off, "Off")
            .title("No game starts the buffer until you select Auto or On"),
        Segment::new(BufferMode::Auto, "Auto")
            .title("A game with focus starts the buffer, and its exit stops it"),
        Segment::new(BufferMode::On, "On").title("fn8 records now: the game, else the desktop"),
    ]
}

/// What the top bar shows for one status: the symbol, the text, the full text for a screen
/// reader, and the error look.
///
/// This is the part of `bufferView` (`ui/src/lib/buffer.ts`) that the top bar of the base
/// needs. The view logic package (`fn8_view::buffer`) owns the full rule with the clip length
/// and the size rule; the shell takes it when it lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusView {
    /// `None`: the waiting mark (`Restarting`).
    pub icon: Option<IconName>,
    /// The tag `Desktop` before the text.
    pub desktop: bool,
    /// The text after the symbol.
    pub text: SharedString,
    /// The text is data (a name, numbers or an error).
    pub data: bool,
    /// The name for a screen reader and the tooltip.
    pub full: SharedString,
    /// The error look: the text color, bold.
    pub error: bool,
    /// The selected cell. `None`: no recorder, the cells are disabled.
    pub mode: Option<BufferMode>,
}

impl StatusView {
    /// The view for `status` (`None`: the recorder does not run). `restarts`: the recorder
    /// left with no `Exit` and starts again.
    pub fn of(status: Option<&Status>, restarts: bool) -> Self {
        let base = |icon, text: &str, full: &str| Self {
            icon,
            desktop: false,
            text: SharedString::from(text.to_owned()),
            data: false,
            full: SharedString::from(full.to_owned()),
            error: false,
            mode: status.map(|status| status.buffer_mode),
        };
        let Some(status) = status else {
            if restarts {
                return base(None, "Restarting", "fn8 starts the recorder again.");
            }
            return base(
                Some(IconName::StateOff),
                "Not running",
                "The recorder is not running",
            );
        };
        match status.state {
            RecorderState::Saving => base(Some(IconName::StateSaving), "Saving", "Saving clip"),
            RecorderState::Buffering
                if matches!(status.health, BufferHealth::Restarting { .. }) =>
            {
                let full = format!(
                    "No video from {} for 5 s. fn8 restarts the buffer.",
                    status.game.as_deref().unwrap_or("the desktop")
                );
                base(None, "Restarting", &full)
            }
            RecorderState::Buffering => match status.game.as_deref() {
                Some(game) => Self {
                    data: true,
                    ..base(
                        Some(IconName::StateBuffering),
                        game,
                        &format!("Buffering: {game}"),
                    )
                },
                None => Self {
                    desktop: true,
                    ..base(Some(IconName::StateBuffering), "", "Buffering: the desktop")
                },
            },
            RecorderState::Error => {
                let text = status.error.as_deref().unwrap_or("Error");
                Self {
                    data: true,
                    error: true,
                    ..base(Some(IconName::StateError), text, &format!("Error: {text}"))
                }
            }
            RecorderState::Off if status.buffer_mode == BufferMode::Auto => base(
                Some(IconName::StateAuto),
                "Auto",
                "Auto. The buffer starts when a game has focus.",
            ),
            RecorderState::Off => base(
                Some(IconName::StateOff),
                "Off",
                "Off. The buffer stays off until you select Auto or On.",
            ),
        }
    }
}

/// The top bar of the window.
#[derive(IntoElement)]
pub struct TopBar {
    view: Entity<AppView>,
    model: Entity<AppModel>,
    active: SharedString,
}

impl TopBar {
    /// The top bar with the tab of the screen `active` selected.
    pub fn new(view: Entity<AppView>, model: Entity<AppModel>, active: SharedString) -> Self {
        Self {
            view,
            model,
            active,
        }
    }
}

impl RenderOnce for TopBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = theme(cx).colors;
        let view = {
            let model = self.model.read(cx);
            let restarts = model.recorder_restarts();
            model
                .status()
                .map(|status| StatusView::of(status, restarts))
        };
        let mut tabs = Vec::new();
        for screen in SCREENS {
            let Some(label) = screen.tab else {
                continue;
            };
            let current = self.active.as_ref() == screen.id;
            let app = self.view.clone();
            let id = screen.id;
            let element_id = ElementId::Name(format!("tab-{id}").into());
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
                        app.update(cx, |app, cx| app.navigate(id, None, window, cx));
                    })
                    .child(text(SharedString::from(format!("tab-{id}-label")), label))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(size::LINE_STRONG))
                            .when(current, |el| el.bg(c.text)),
                    )
                    .children(ring),
            );
        }
        let status = view.as_ref().map(|view| {
            div()
                .id("buffer-status")
                .role(Role::Status)
                .aria_label(view.full.clone())
                .flex()
                .items_center()
                .gap(px(size::SPACE_2))
                .min_w_0()
                .px(px(size::SPACE_4))
                .whitespace_nowrap()
                .text_color(if view.error { c.text } else { c.text_secondary })
                .when(view.error, |el| el.font_weight(FontWeight::BOLD))
                .map(|el| match view.icon {
                    Some(icon) => el.child(Icon::new(icon, c.text)),
                    None => el.child(Mark::new("status-wait", MarkKind::Wait)),
                })
                .when(view.desktop, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(16.0))
                            .px(px(size::SPACE_1))
                            .border(px(size::LINE))
                            .border_color(c.stroke_control)
                            .text_color(c.text_secondary)
                            .type_style(font::CAPTION_STRONG)
                            .child(text("status-desktop", "DESKTOP")),
                    )
                })
                .when(!view.text.is_empty(), |el| {
                    el.child(if view.data {
                        data("status-text", view.text.clone())
                    } else {
                        text("status-text", view.text.clone())
                    })
                })
        });
        let mode = view.as_ref().and_then(|view| view.mode);
        let mode_model = self.model.clone();
        div()
            .id("topbar")
            .flex()
            .flex_none()
            .items_stretch()
            .h(px(size::TOPBAR_HEIGHT))
            .border_b(px(size::LINE))
            .border_color(c.stroke)
            .bg(c.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(56.0))
                    .bg(c.inv)
                    .text_color(c.on_inv)
                    .type_style(font::BODY_STRONG)
                    .child(text("brand", "fn8")),
            )
            .child(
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

#[cfg(test)]
mod tests {
    use super::*;

    fn status(state: RecorderState) -> Status {
        let mut status = fn8_ui::backend::sample_status();
        status.state = state;
        status
    }

    #[test]
    fn views_of_the_states() {
        let stopped = StatusView::of(None, false);
        assert_eq!(stopped.text.as_ref(), "Not running");
        assert!(stopped.mode.is_none());
        assert_eq!(StatusView::of(None, true).text.as_ref(), "Restarting");

        let game = StatusView::of(Some(&status(RecorderState::Buffering)), false);
        assert_eq!(game.text.as_ref(), "Valorant");
        assert!(game.data);

        let mut desktop = status(RecorderState::Buffering);
        desktop.game = None;
        assert!(StatusView::of(Some(&desktop), false).desktop);

        let mut off = status(RecorderState::Off);
        off.buffer_mode = BufferMode::Off;
        assert_eq!(StatusView::of(Some(&off), false).text.as_ref(), "Off");
        off.buffer_mode = BufferMode::Auto;
        assert_eq!(StatusView::of(Some(&off), false).text.as_ref(), "Auto");

        let mut error = status(RecorderState::Error);
        error.error = Some("No video".into());
        let error = StatusView::of(Some(&error), false);
        assert!(error.error && error.text.as_ref() == "No video");
    }
}
